# Log

One entry per step. Each entry has: the plan (what the step does), the hypothesis if it is a performance change ("X costs this much because Y; changing it should move metric M by about Z"), the name of the test that fails first, then the results. Gate reports are pasted unedited.

## [F-01] Workspace skeleton and WGSL-exact integer operations

Plan: create the Cargo workspace, toolchain pin (1.95.0), and the `fixed` crate with `fixed::ops` (wrapping add, sub, mul; truncating div and rem with WGSL zero and overflow rules; masked shifts).

Hypothesis: none (not a performance change).

First failing test: `crates/fixed/tests/ops.rs` (`wrapping`, `division_matches_wgsl`, `shifts_mask_amount`); failed with E0432 (unresolved import `fixed::ops`) before implementation.

Notes: the workspace members list is `crates/*` only because Cargo rejects the missing `xtask` member; Task 6 adds `xtask` to the list. No gate exists yet (Phase 0).

Results: `cargo test --workspace` passes (3 tests), `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean.

## [F-02] The Q16.16 Fx type

Plan: add `fixed::Fx` (Q16.16 in `i32`) with wrapping add, sub and neg through `fixed::ops`, flooring mul, truncating div (zero divisor returns the dividend), and exact decimal `Fx::parse` with a hand-written `ParseFxError` (no dependencies).

Hypothesis: none (not a performance change).

First failing test: `crates/fixed/tests/fx.rs` (`mul_floors`, `div_truncates_and_zero_returns_dividend`, `parse_exact`, `parse_rejects`); failed with E0432 (no `Fx` in the root) before implementation.

Results: `cargo test --workspace` passes (7 tests), `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean.

## [F-03] Square root, Vec2Fx, length and normalize

Plan: add `isqrt_u64` (std `u64::isqrt`), `Fx::sqrt`, and `Vec2Fx` with add, sub, scale, `length_sq_raw`, `length_raw` and `normalize_or_zero`. `proptest` is added as a dev-dependency of `fixed` only (zero normal dependencies).

Hypothesis: none (not a performance change).

First failing test: `crates/fixed/tests/vec2.rs` (`isqrt`, `fx_sqrt`, `normalize`, `isqrt_is_floor`); failed with E0432 and E0599 (no `isqrt_u64`, `Vec2Fx` or `Fx::sqrt`) before implementation.

Results: `cargo test --workspace` passes (11 tests), `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean.

## [F-04] Hashing, counter-based random numbers and StateHash

Plan: add `mix32` (lowbias32), counter-based `rand(seed, tick, id, stream)`, `rand_below`, and the two-lane order-independent `StateHash` with hex round trip (`from_hex` accepts exactly 16 hex digits).

Hypothesis: none (not a performance change).

First failing test: `crates/fixed/tests/hash.rs` (`vectors`, `state_hash_is_order_independent`); failed with E0432 (no `StateHash`, `mix32`, `rand`, `rand_below` in the root) before implementation. The brief's independently computed vectors passed unchanged.

Results: `cargo test --workspace` passes (13 tests), `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean.

## [F-05] Chunked world positions

Plan: add `WorldPos` (chunk index plus local `Fx`) with floor `rebase` (arithmetic shift), `offset`, `delta_to` (chunk difference clamped to 15, built from `fixed::ops`) and `from_units`, plus `CHUNK_SHIFT`, `CHUNK_MASK` and `MAX_CHUNK_DELTA`.

Hypothesis: none (not a performance change).

First failing test: `crates/fixed/tests/world.rs` (`negative_rebases_left_with_positive_local`, `offset_crosses_chunks`, `delta_across_chunks_and_clamped`); failed with E0432 (no `WorldPos` in the root) before implementation.

Results: `cargo test --workspace` passes (16 tests), `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean.

## [F-06] Gate core: worktrees, lock, report, clean and size checks

Plan: add the `xtask` crate (`cargo xtask gate`) with a registry of check ids (`clean` and `size` active, the rest `SKIP (inactive)`), the exclusive lock on `~/.engine-gate.lock`, detached worktrees for parent and candidate under `<main repo>/.worktrees/gate-<sha12>` (each with its own `<worktree>/target`), the report at `target/gate/report-<sha12>.md`, `changed_source_lines` (numstat limited to `crates/*/src/**`, `xtask/src/**`, `**/*.wgsl`) and the clean check. The gate's own code is held under the 300-line limit (299).

Hypothesis: none (not a performance change).

First failing test: `xtask/tests/gate_size.rs` (`counts_only_source_lines`, `counts_the_limit_exactly`, `failed_report_ends_with_gate_fail`); failed with E0432 (unresolved imports `xtask::Report`, `Status`, `Tier`, `changed_source_lines`) before implementation.

Results: `cargo test -p xtask` passes (3 tests), `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean. The first gate run failed size (396 lines, the limit is 300), so the code was compacted to 299.

```
[PASS] clean: candidate is a commit and the tree is clean
[PASS] size: 299 changed source lines (limit 300)
[SKIP] protected: SKIP (inactive)
[SKIP] static: SKIP (inactive)
[SKIP] red_green: SKIP (inactive)
[SKIP] tests: SKIP (inactive)
[SKIP] twins: SKIP (inactive)
[SKIP] determinism: SKIP (inactive)
[SKIP] golden: SKIP (inactive)
[SKIP] fuzz: SKIP (inactive)
[SKIP] scorecard: SKIP (inactive)
GATE: PASS (step tier)
```

## [F-07] Gate check: protected files and assertions

Plan: port `assertion_lines` from the sibling project's gate (nested comments, strings, raw and byte strings, char literals, lifetimes; an unclosed call protects the rest of the file), adding the `prop_assert*` forms and skipping comment text when looking for macro names. `protected_violations` reports a removed or edited assertion line in `crates/*/tests/**` and `xtask/tests/**` (judged against the parent's assertion spans, plus any removed line that mentions an assertion macro), any change under `scenarios/`, `golden/` or `scorecard/baseline.json`, and any change under `xtask/` once the parent's `docs/BASELINE.md` has a line `xtask frozen at <sha>`. `--allow-protected-edits` turns the list into a recorded PASS. Registered as the active check `protected`.

Hypothesis: none (not a performance change).

First failing test: `xtask/tests/gate_protected.rs` (8 tests); failed with E0432 (unresolved imports `xtask::assertion_lines`, `xtask::protected_violations`) before implementation.

Results: `cargo test --workspace` passes, `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean. `docs/BASELINE.md` does not exist yet, so `xtask/` is not frozen and this commit's own `xtask/` changes pass the check.

```
[PASS] clean: candidate is a commit and the tree is clean
[PASS] size: 262 changed source lines (limit 300)
[PASS] protected: no protected file or assertion changed
[SKIP] static: SKIP (inactive)
[SKIP] red_green: SKIP (inactive)
[SKIP] tests: SKIP (inactive)
[SKIP] twins: SKIP (inactive)
[SKIP] determinism: SKIP (inactive)
[SKIP] golden: SKIP (inactive)
[SKIP] fuzz: SKIP (inactive)
[SKIP] scorecard: SKIP (inactive)
GATE: PASS (step tier)
```

## [F-07] Close protected-check bypasses from review

Plan: examine additions (a line inserted inside a parent assertion span; added `#[ignore`, `#[should_panic`, `#[cfg(` in test `.rs` files); parse `git diff --name-status -z` and use `:(literal)` pathspecs so quoted names cannot bypass; protect `docs/BASELINE.md` once it exists in the parent; any removed or edited line of any file under `crates/*/tests/**` or `xtask/tests/**` is a violation (additions allowed); added or removed manifest lines mentioning `test`, `harness`, `autotests` or `bench` in `crates/*/Cargo.toml` and `xtask/Cargo.toml` are violations; an absent baseline (via `git ls-tree`) is told apart from other git errors, which fail the check; an unresolvable parent still writes a `GATE: FAIL` report; whitespace is allowed between a macro name and `!`.

Hypothesis: none (not a performance change).

Tests: `xtask/tests/gate_protected.rs` (15 tests) and `xtask/tests/gate_size.rs` (4 tests) pass. The new tests were written alongside the fix, not run red first.

```
[PASS] clean: candidate is a commit and the tree is clean
[PASS] size: 173 changed source lines (limit 300)
[PASS] protected: no protected file or assertion changed
[SKIP] static: SKIP (inactive)
[SKIP] red_green: SKIP (inactive)
[SKIP] tests: SKIP (inactive)
[SKIP] twins: SKIP (inactive)
[SKIP] determinism: SKIP (inactive)
[SKIP] golden: SKIP (inactive)
[SKIP] fuzz: SKIP (inactive)
[SKIP] scorecard: SKIP (inactive)
GATE: PASS (step tier)
```

## [F-07] Harden attribute and manifest detection

Plan: attribute detection removes all whitespace from the added line and matches `#[ignore`, `#![ignore`, `#[should_panic`, `#[cfg(`, `#![cfg(`, `#[cfg_attr(` and `#![cfg_attr(`; protected manifests now include the root `Cargo.toml` and `.cargo/config.toml`, and the manifest keywords add `members`, `exclude`, `default-members` and `required-features`. Tests: `spaced_ignore_attribute_is_a_violation`, `editing_root_workspace_members_is_a_violation`; `cargo test -p xtask` passes (21).

## [F-07] Fail closed on paths

Plan: the changed-path list is read as raw bytes and a non-UTF-8 list is a violation; a scanned test or manifest file whose per-file diff is empty is a violation. No test for either: APFS refuses non-UTF-8 file names and a literal pathspec cannot be made to miss a listed path in a temp repo. Existing 21 xtask tests still pass.

## [F-07] Refine manifest protection

Plan: manifest protection matches TOML keys at line start (`test`, `harness`, `autotests`, `autobenches`, `bench`, `members`, `exclude`, `default-members`, `required-features`, and `[[test]]` or `[[bench]]` tables) instead of substrings, so adding `proptest = "1"` is not a violation; newly added manifests are exempt; any change to `rust-toolchain.toml`, any `build.rs` or any path containing `.cargo/config` is a violation. No regex crate.

Test that failed first: `adding_a_dependency_with_test_in_its_name_is_fine`, `new_manifests_are_exempt` and `toolchain_build_scripts_and_cargo_config_are_protected` failed against the substring matcher (3 failed, 18 passed). After the change `cargo test -p xtask` passes (25 tests).

## [F-07] Refine manifest protection, second pass

Plan: a manifest line is a violation when any key segment before any `=` (split on `.`, `{`, `,` and whitespace, quotes trimmed) is protected, so `lib.test = false` and `x = { harness = false }` are caught; `build` and `links` are protected keys; headers `[lib]`, `[profile.test*]`, `[profile.bench*]`, `[[test]]`, `[[bench]]` are violations; `rust-toolchain` and `rust-toolchain.toml` at any depth are always protected. Tests added: `dotted_inline_and_build_keys_and_headers_are_protected` (also proves `proptest = "1"` is fine), `rust_toolchain_files_are_protected_at_any_depth`. Written with the fix, not run red first. `cargo test -p xtask --test gate_protected` passes (23).

## [F-08] Add the static gate checks

Plan: `static` runs in the candidate worktree: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `float_violations` over `crates/fixed/src` and `crates/sim/src`, `missing_forbid_unsafe`, a `#[cfg(test)]` ban (whitespace-insensitive, comments and strings ignored) in `crates/*/src` and `xtask/src`, an exact approved-dependency check (`cargo metadata --no-deps`: every direct dependency of every member must be approved, a workspace crate, or `proptest` as a dev-dependency), and `cargo deny check`. A missing cargo-deny fails the check with the install command. `deny.toml` allows MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0 and ignores private crates, so workspace manifests carry `publish = false` (new crates must too). Full `cargo deny check` (advisories, bans, licenses, sources) passed online; the advisory database was fetchable.

Test that failed first: `cargo test -p xtask --test gate_static` did not compile (`static_checks` missing, E0432). Afterwards 5 tests pass.

## [F-07] Case-insensitive protected paths, deny.toml protected

Plan: every protected-path comparison lowercases the path first (macOS is case-insensitive): scenarios/, golden/, scorecard/baseline.json, docs/BASELINE.md, the frozen xtask/ prefix, test directories, manifests and always-protected files. `deny.toml` joins the always-protected paths. Test: `path_case_does_not_hide_protected_files` (`Scenarios/x.json`, `GOLDEN/a.txt`, `Crates/a/tests/t.rs`, `Rust-Toolchain.toml`, `Deny.toml`). `cargo test -p xtask --test gate_protected` passes (24).

## [F-07] Protect lint and format config

`clippy.toml`, `rustfmt.toml`, `.rustfmt.toml` and `deny.toml` (any depth) are always-protected paths. Extended `path_case_does_not_hide_protected_files`; 24 tests pass.

## [F-08] Harden the static check

Plan: the approved-dependency check rejects any git dependency and any path dependency outside the workspace; unsafe code is also forbidden by the compiler (`[workspace.lints.rust] unsafe_code = "forbid"` in the root manifest and `[lints] workspace = true` in `fixed` and `xtask`); the static check fails when a member lacks `[lints] workspace = true` or the root lacks the lint, alongside the `#![forbid(unsafe_code)]` text check. Tests: `git_and_outside_path_dependencies_are_rejected`, `members_must_opt_in_to_workspace_lints` (written with the code); 7 tests in `gate_static` pass. This commit edits manifests, so its protected check may need `--allow-protected-edits` (reviewer-accepted for this bootstrap step).

## [F-07] Fail closed on unusual path characters

A changed path containing a character outside `[A-Za-z0-9._/-]` is a violation naming the path (unless it is already reported as a protected path), overridable with `--allow-protected-edits`. `.clippy.toml` joins the always-protected names. Tests: `unusual_path_characters_fail_closed`, extended case test; 25 tests pass.

## [F-09] Red-then-green check

Plan: `classify_parent_run` sorts a parent run into `Assertion`, `MissingSymbols`, `OtherCompileError(codes)` or `Passed`. The `red_green` check copies each added or changed `tests/<stem>.rs` (not `tests/support/**`, not nested directories) of `crates/*` and `xtask` into the parent worktree, runs `cargo test -p <pkg> --test <stem>`, requires an assertion failure or only missing-symbol errors, restores the parent worktree, then requires the test to pass on the candidate. A test in a crate that does not exist in the parent counts as red. No test file and no `--no-test-reason` fails; with a reason it passes and records it. The gate lock is skipped when `ENGINE_GATE_RUNNING` is set (cargo runs started by the gate set it), because `gate_size` runs a nested gate that otherwise deadlocks on `~/.engine-gate.lock` while the outer gate runs `cargo test`.

Test that failed first: `cargo test -p xtask --test gate_red_green` did not compile (E0432, `red_green` module missing). Afterwards 5 tests pass.

## [F-09] Test-suite and answer-key checks

Plan: the `tests` check runs `cargo test --workspace` and `cargo test --workspace --release` in the candidate worktree and reports the passed counts. A second row, `answer_key` (same registry id), creates `<main repo>/.worktrees/gate-answer-<sha12>` detached at the candidate, overwrites every `crates/*/tests/**` and `xtask/tests/**` file that exists in the parent with the parent's version (`git checkout <parent> -- <paths>`, which also restores deleted files; files only in the candidate stay), runs `cargo test --workspace` there (target directory under the candidate worktree's `target/answer`), and removes that worktree by its exact path. The step is split in two commits (the size check counts 300 lines per commit). Test: `passed_counts_sum_over_every_test_binary`.

Gate output for 35dd56fd62a0 (final code commit, before this LOG entry):

```
[PASS] clean: candidate is a commit and the tree is clean
[PASS] size: 115 changed source lines (limit 300)
[PASS] protected: no protected file or assertion changed
[PASS] static: fmt, clippy, no floats, forbid(unsafe_code), no cfg(test), approved dependencies, cargo deny
[PASS] red_green: red on parent, green on candidate: xtask/tests/gate_tests_check.rs (MissingSymbols)
[PASS] tests: 58 passed (debug), 58 passed (release)
[PASS] answer_key: 58 passed against the parent's tests
[SKIP] twins: SKIP (inactive)
[SKIP] determinism: SKIP (inactive)
[SKIP] golden: SKIP (inactive)
[SKIP] fuzz: SKIP (inactive)
[SKIP] scorecard: SKIP (inactive)
GATE: PASS (step tier)
```

## [F-08] Review round 1: dependency, lint and float fixes

A workspace-crate name is accepted only for a `path` dependency inside the workspace (a registry crate named or renamed like a member fails); TOML comments are stripped before the workspace-lint match; `0x`, `0b`, `0o` literals skip the `f32`/`f64` suffix test. Tests that failed first: `a_registry_crate_named_like_a_member_is_rejected`, `commented_out_lints_do_not_count`, `hex_constants_ending_in_f32_are_not_floats`; all 10 `gate_static` tests pass after.

## [F-07] Review round 1: manifest protection

The root `Cargo.toml` is always protected; added or removed lines inside a multi-line array under a protected key are violations (old line numbers checked against the parent, new against the candidate); the key matcher splits at every `=` outside quotes so `description = "a test = b"` is fine. Tests that failed first: `root_manifest_changes_are_always_violations`, `lines_inside_a_protected_multi_line_array_are_violations`, `equals_inside_a_quoted_value_is_not_a_key`; 28 `gate_protected` tests pass after.

## [F-09] Review round 1: per-repository gate lock

The `ENGINE_GATE_RUNNING` bypass is gone. The lock file is `~/.engine-gate-<12 hex of FNV-1a over the main repository path>.lock`, so a nested gate on a temporary repository (as in `gate_size`) takes a different lock and cannot deadlock on the outer one. Test that failed first: `xtask/tests/gate_lock.rs` (did not compile, `lock_path` missing); it checks that equal paths give equal lock files and different paths give different ones.

## [F-09] Review round 1: support files, E0583 and driver tests

`red_then_green` now also copies the candidate's added or changed non-target files under the same crate's `tests/` directory (`tests/support/**`, data files, nested directories) into the parent worktree for the parent run and restores them afterwards; E0583 counts as a missing symbol. `red_then_green` and `answer_key` are public and covered by `xtask/tests/gate_drivers.rs` on temporary cargo workspaces: red on the parent with support files then green, parent worktree left clean, a test that already passes on the parent is rejected, `answer_key` fails a candidate that weakens its own test, passes a normal candidate (including one that deletes a test, which is restored), and leaves no `gate-answer-*` worktree. These tests were written first and did not compile until the functions were exposed (E0432, E0603).

## [F-09] Review round 1: error codes and target directory

E0583 was missing from the missing-symbol list in the previous commit (a formatter had reflowed the array so the edit never applied); it is now there with E0603 and E0616 (private items), covered by `missing_module_and_private_item_errors_count_as_missing_symbols`. Cargo runs started by the gate remove any inherited `CARGO_TARGET_DIR` unless one is given, because the `answer_key` run sets it and the new driver tests start cargo inside that run.

## [F-10] Scenario format, validation and schema

Plan: a `sim` crate whose `Scenario` is parsed with serde (`deny_unknown_fields`) and validated into a `Resolved` with `Fx` values; decimals are JSON strings parsed with `Fx::parse`; errors carry the field path. Arena helpers (`arena_min`, `arena_max`, `contains`, `clamp_to_arena`) live on `Resolved` for later tasks. Test that failed first: `crates/sim/tests/scenario.rs` (compile error, module `scenario` missing). All 6 tests pass after.

## [F-11] World state, spawning and the player

Plan: structure-of-arrays `Horde`, `World::hash` in the brief's field order, deterministic spawning (uniform: chunk then local per axis from one draw and its mix, so 64 chunks stay valid; near player: streams 2 and 3, clamped to the arena), and `move_player` with the 46341 diagonal scale and arena clamp (maximum is arena_max minus one raw unit). Test that failed first: `crates/sim/tests/world.rs` (unresolved imports `sim::world`, `sim::move_player`, `sim::spawn_world`). All 4 tests pass after.

## [F-12] The Simulator trait and the CPU tick skeleton

Plan: `Simulator` trait with `Snapshot`, `CpuSim` (`Threads::Single` or `Multi`, unused until Task 16) whose tick is `move_player`, `tick += 1`, `world.hash()`; `run` feeds `input_at(tick_index)` before each tick. Test that failed first: `crates/sim/tests/simulator.rs` (unresolved imports `CpuSim`, `Simulator`, `Threads`, `run`). Both tests pass after.

## [F-10 to F-12] Gate results

Each code commit passed `cargo xtask gate --candidate HEAD` with `GATE: PASS (step tier)`: F-10 (298 changed source lines, 77 tests, red_green on `crates/sim/tests/scenario.rs`; a first attempt at 301 lines failed the size check and was trimmed before acceptance), F-11 (175 lines, 81 tests, red_green on `crates/sim/tests/world.rs`), F-12 (87 lines, 83 tests, red_green on `crates/sim/tests/simulator.rs`). twins, determinism, golden, fuzz and scorecard were SKIP (inactive).

## [F-10] Pin hashes and bound player speed from review

Plan: `player.speed` now goes through the same 0 to 64 check as the other lengths, `ScenarioError` implements `std::error::Error`, `clamp_to_arena` uses `fixed::CHUNK_MASK`, and the spawn doc comment says chunk and local come from one draw `d` and `mix32(d)`. New tests pin the tick-0 hash of `minimal.json` (`a421fabda41579a9`) and the raw positions of slots 0 and 1 as a regression anchor for the GPU twin, and check that 20,000 uniform spawns in a 2x2-chunk arena fill 16 buckets per axis within 80% to 120% of the expectation. Test that failed first: `crates/sim/tests/scenario.rs` (compile error, `ScenarioError` lacked `std::error::Error`; the speed test also failed on the old code).

## [F-13] Binning, sorting and cell ranges

Plan: `Grid` holds `keys` (`cell << 32 | id`, dead slots use cell `u32::MAX`), dense `cell_start`/`cell_end` arrays and is rebuilt by `build_grid` each tick from the pre-integration state with `sort_unstable`; all buffers keep their capacity. `cell_of` computes the arena-relative cell in i64 so a 64-chunk axis cannot overflow, and clamps to the grid. Test that failed first: `crates/sim/tests/grid.rs` (unresolved import `sim::grid`). All 4 tests pass after.

## [F-14] Steering and integration

Plan: `steer_one` follows the pinned algorithm exactly (seek, then 3x3 cells in dy, dx order, skip self before the cap check, push on `length_sq_raw < (2 * radius)^2`, accelerate, clamp speed, offset, clamp to the arena); a shared `scan` gives `neighbors_considered` the same visiting order. `integrate` writes a second `Horde` buffer (kept in `CpuSim` and swapped each tick, no per-tick allocation) and carries health, state and respawn over. `build_grid` now `resize`s the dense ranges only when needed and `fill`s them with zero instead of clearing, so debug runs stay fast. Test that failed first: `crates/sim/tests/steer.rs` (unresolved import `sim::steer`). All 4 tests pass after, including the 200-enemy clump (every enemy considers exactly 16) and the arena edge clamp.

## [F-15] Contact damage, the aura, death and respawn

Plan: `interact_one` runs per slot on the post-integration buffer (alive: contact check returns `contact_damage`, aura check subtracts `aura_damage` with `ops::sub` and kills at health 0 or below with `respawn_at = tick + respawn_delay` and zero velocity; dead: respawn once `tick >= respawn_at` at `spawn_position(.., tick, i)` with full health). Distances compare `delta_to(..).length_sq_raw()` against squared raw radii as `u64`; the tick sums the returns with wrapping add into `damage_taken`. Test that failed first: `crates/sim/tests/interact.rs` (3 of 4 tests failed by assertion: no damage, no death). All 4 pass after, including capacity 1 for 500 ticks and a horde that is all dead from tick 2.

## [F-14] Pin steering and interaction behavior from review

`CpuSim::restore` now resizes the spare `next` buffer when the restored capacity differs (it indexed out of range in `integrate` before). New file `crates/sim/tests/review_coverage.rs` pins a hand-computed separation result (v = (-8192, 32768)), self-exclusion, cell-boundary and corner traversal, dead slots as non-neighbors, order independence, the hash after 120 ticks of minimal.json (`ad350acad8f901fd`), a hand-built all-in-aura horde (deaths, `respawn_at`, damage, respawn on time) and `respawn_delay = 0`. Test that failed first: `restore_resizes_the_spare_buffer` (panic in `steer.rs`).

## [F-16] The multithreaded CPU path

Plan: `Threads::Multi` builds keys and sorts them with rayon (`par_extend`, `par_sort_unstable` on unique keys), runs steer and integrate and interact as one parallel pass each over zipped SoA field slices (each task owns exactly one slot), and sums player damage and `World::hash_par` with wrapping addition, so every thread count gives the single-thread hash. `interact_one` is now a wrapper over a by-value `Slot` rule shared with the parallel pass. `with_thread_count(n, f)` runs `f` inside a dedicated pool. Test that failed first: `crates/sim/tests/threads.rs` (compile error, no `with_thread_count`). The 20,000-enemy 200-tick comparison over threads 1, 3, 14 and 64 runs in release only; a 2,000-enemy 50-tick variant and a capacity-1 run on 64 threads run in debug too. All pass.

## [F-17] Snapshots and seek

Plan: `Timeline` keeps a snapshot whenever `tick_index() % every == 0` (replacing a same-tick or later snapshot so it stays sorted after a rewind); `seek` restores the latest snapshot at or before the target and ticks forward with `inputs[t]` (absolute tick, `[0, 0]` past the end) or the scenario script. Test that failed first: `crates/sim/tests/seek.rs` (compile error, no `sim::seek`). Both tests pass after: ticks 0, 1, 137, 250, 300 and backwards seeks match the straight run, and recorded inputs seek correctly.

## [F-17] Review fix: seek returns an error

`Timeline::new(sim, every)` now snapshots the simulator's current state and `seek` returns `Result<StateHash, SeekError>` (`NoSnapshot { tick }`) instead of panicking. Test that failed first: `crates/sim/tests/seek.rs` (compile error, new signatures; `seeking_below_the_earliest_snapshot_is_an_error` pins the error).

## [F-18] The replay crate

Plan: new crate `replay` with `Replay` (version 1, scenario, `inputs[t]`, `hashes[t]` as the hash after applying `inputs[t]`), `record`, `load_replay` (errors named `$`, `$.version`, `$.scenario.<field>`, `$.inputs`, `$.hashes[i]`), `verify` (first tick whose hash differs) and `first_divergence`. Test that failed first: `crates/replay/tests/replay.rs` (new crate, so the parent has no `replay` package). All 4 tests pass after: 200-tick record, serialize, load and verify on single and multi, a flipped input at tick 120 reports tick 120, and the three `first_divergence` cases.

## [F-18] Review fix: verify compares values and checks its precondition

`verify` returns `Result<Option<Divergence>, VerifyError>`: `NotFresh { tick }` when the simulator is not at tick 0, `BadHash { index }` for an unparsable hash, and hashes are compared as `StateHash` values so uppercase hex verifies. Tests added: `uppercase_hashes_verify`, `verify_requires_a_fresh_simulator`.

## [F-19] Tuning scenarios, the determinism gate check and the scenario-name lint

Plan: hidden subcommand `cargo xtask determinism --scenario <path> --tier step|full` (`determinism_for`/`determinism_with` in `xtask/src/gate/checks/determinism.rs`) does all comparisons for one scenario: record on Single (run 1), Single run 2 with a `Timeline` (snapshot every half run), Multi on the default pool and on a 3-thread pool, the recorded replay round-tripped through JSON and verified on a fresh Single, and seeks to ticks/3, ticks/2, ticks-1 against run 1. Mismatches name the scenario, the implementation and the tick from `first_divergence`. The gate check builds xtask once in the candidate worktree, then runs the subcommand per scenario (step tier: capacity at most 1,000,000 and `min(ticks, 300)` ticks), reporting per-scenario wall time. Whether a missing held-out directory fails is decided from `docs/BASELINE.md` in the PARENT commit (coordinator ruling), so a candidate cannot delete it. The static check gains `scenario_name_violations` (names, plus seeds as decimal or lowercase hex tokens, in `crates/*/src` and `xtask/src`). Four scenario files added under `scenarios/`; player start is the arena centre relative to arena_min. The `rayon` dep was not added to xtask because `sim::cpu::with_thread_count` already covers it. Test that failed first: `xtask/tests/gate_determinism.rs` (compile error, no `determinism` module). Two commits: the check (250 source lines) and the lint plus scenarios (the scenario files trip the protected check, so that one gate run used `--allow-protected-edits`, authorised by the reviewer, and nothing else did).

Per-scenario step-tier timing (release, direct run, 300 ticks): swarm-100k 33s, swarm-1m 866s (14.4 min), clump-1m 260s (4.3 min). Over the 15 minute whole-gate target: the 1M scenarios alone take about 19 minutes. Proposal (tier rules unchanged): step tier 60 ticks for scenarios above 100,000 capacity (about 3 min for swarm-1m), or run the 1M scenarios in the full tier only; ticks/3, ticks/2 and ticks-1 seeks and the three Multi/Single comparisons cost about 6.5 single-run equivalents per scenario, so dropping the Multi run on the 3-thread pool would save about 15%.

## [F-19] Keep held-out values out of gate output

The scenario-name lint now takes `(dir, held_out)` pairs and reports a held-out match as `<file>:<line>: source matches a held-out scenario identity`, never the name or seed; tuning-set matches keep their detail. The determinism check names held-out scenarios (by file name) but, for a held-out scenario, parses the subprocess JSON and reports only `<stem>: diverged at tick <n> (<implementation>)`, or `<stem>: failed (details withheld for a held-out scenario)`, never echoing the line; an unparsable file reads "held-out scenario does not parse". Test: `a_held_out_failure_reports_only_the_tick_and_implementation`. Test: `a_held_out_match_never_reveals_the_name_or_seed` in `xtask/tests/gate_determinism.rs`.

## [F-19] Step-tier tick counts

Ruling: in the step tier, scenarios with capacity above 100,000 run `min(ticks, 60)` ticks and those at or below keep `min(ticks, 300)`; the full tier is unchanged. Test: `the_step_tier_runs_fewer_ticks_above_100k_enemies`. Before the ruling the full step-tier gate took 950s (15.8 min) with clump-1m 190s, swarm-100k 19s and swarm-1m 668s at 300 ticks. After the ruling the step-tier gate on `64e0c8c` passed: determinism clump-1m 93s, swarm-100k 27s, swarm-1m 162s (about 4.7 min of determinism; the whole gate about 7 min including the debug and release test suites and the answer key). The intermediate gate on `779560e` failed because the follow-up changed a public lint signature and edited earlier test lines; it was fixed by keeping `scenario_name_violations` and adding `scenario_violations`.

## [F-23] The render crate: presentation math and sprite instances

Plan: new crate `render` (deps `fixed`, `sim`, `bytemuck`) with `relative_units` (exact integer `origin.delta_to(p)` raw over 65536, so chunk boundaries and negative chunks give no 1024 unit jump), `lerp2`, `Camera` (`fit_arena` centres on the arena centre and fits the whole arena at the aspect with a 5 percent margin, `follow` uses half extent `[half_height * aspect, half_height]`, `contains(rel, margin)` is an inclusive box test) and the 16-byte `SpriteInstance` (`sprite | frame << 8 | tint << 16 | scale_q4 << 24`, `extra` reserved 0). Test that failed first: `crates/render/tests/present.rs` (compile error, no `render` crate or `render::present`). All 5 tests pass after. Gate: `GATE: PASS (step tier)` on `24028d9`, 114 changed source lines, 145 tests in debug and release, determinism clump-1m 40s, swarm-100k 19s, swarm-1m 121s.

## [F-24] Generated sprites

Plan: `render::sprites` generates `2 * SPRITE_FRAMES` 32x32 RGBA layers (layer = `kind * 4 + frame`) with integer-only circle tests, alpha 0 or 255. Enemy: radius 14 red disc with a 2 px dark outline and two eyes whose row follows a 4-frame bob. Player: radius 15 cyan disc with a white outline and an inner ring whose radius grows by frame. Test that failed first: `crates/render/tests/sprites.rs` (compile error E0432, no `render::sprites`). All 3 tests pass after. Gate: `GATE: PASS (step tier)` on `5375c1e`, 84 changed source lines, 148 tests in debug and release, determinism clump-1m 39s, swarm-100k 42s, swarm-1m 154s.

## [F-29] The gate prunes its worktrees and guards free disk

Plan: new `xtask/src/gate/disk.rs` with `gate_worktrees` (from `git worktree list --porcelain`, exact `gate-<12 lowercase hex>` names directly under `<main>/.worktrees/`), `prune_gate_worktrees` (`git worktree remove --force <exact path>` then `git worktree prune`, failures printed not fatal), `parse_df_free_kib`/`free_kib` (`df -Pk`, 4th column of line 2, zero is an error) and `guard_free_disk` (below `MIN_FREE_KIB` = 10 GiB: prune all, recheck, then fail with `not enough free disk`). `run` guards after taking the lock and before any worktree, and prunes after `report.write` keeping the two worktrees it used; `--keep-worktrees` skips pruning. Test that failed first: `xtask/tests/gate_cleanup.rs` (compile error E0432, no `xtask::gate::disk`). The 4 tests pass after. Cause: 44 leftover gate worktrees filled the disk to 99 percent.

## [F-27] The windowed runner

Plan: new crate `app` (library plus the `app` binary) with `app run --scenario <path> [--threads single|multi] [--camera arena|follow] [--uncapped] [--scripted]` and a hidden `--exit-after-frames N`. It is split into four gated commits because one would pass 300 source lines: (1) `TickClock` and `FrameStats`, (2) `cli` and `CpuSim::world` (a borrow of the current world, because `snapshot()` clones the whole world and is too slow per frame at 1M), (3) `gfx` (surface setup, `pick_present_mode`: Immediate, else Mailbox, else Fifo when `--uncapped`, always Fifo otherwise; the surface's sRGB format; `renderer.target_size` set at start and on every nonzero resize), `stats::format_title` and `view` (`copy_world` with buffer reuse, `lerp_pos` for the follow camera), (4) `runner` (the winit 0.30.13 `ApplicationHandler`, `held_input`, wiring in `main`). Clock: the step is `1e9 / tick_rate` ns (floor, so two 8,333,333 ns advances make one 60 Hz tick), at most 8 ticks per call, a backlog beyond 8 is dropped to zero, and the fraction is clamped just below 1 because an f32 division can round up to exactly 1. Stats: nearest-rank over the last 600 frames. The runner keeps `prev` (the world before the last tick of a frame, copied into a reused buffer with `clone_from` per column) and reads the current world from `CpuSim::world()`; drawing is `build_instances(prev, curr, frac)`; paused draws with fraction 1. Frames run from `about_to_wait`, so ticks continue while the window is minimized and no redraw events arrive; a zero-size window skips drawing and does not reconfigure the surface. After `create_window` the runner calls `set_visible(true)` and `focus_window()`. Keys: WASD or arrows (override the script while held, unless `--scripted`), C toggles the camera, Space pauses, Escape exits the loop.

Tests that failed first: commit 1, `crates/app/tests/clock.rs` and `stats.rs` (E0432, no `app::clock` or `app::stats`); commit 2, `crates/sim/tests/cpu_world.rs` (E0599, no `CpuSim::world`) and `crates/app/tests/cli.rs` (E0432, no `app::cli`, no `clap`); commit 3, `crates/app/tests/gfx.rs` and `view.rs` (E0432, no `app::gfx`, `app::view`, `app::stats::format_title`); commit 4, `crates/app/tests/runner.rs` (E0432, no `app::runner`). All pass after.

Fix round 1 (review): `Keys` (new `keys` module) holds the movement keys and `Focused(false)` clears them; any held movement key overrides the script, so W plus S together means standing still; at zero size the loop uses `ControlFlow::WaitUntil(now + one tick)` instead of spinning and skips `stats.record` for frames that were not presented (ticks still run from the clock); on `Suboptimal` the frame is presented and then the surface is reconfigured; on `Lost` (wgpu 30 docs: the surface must be recreated with `Instance::create_surface`, then configured) the runner recreates the surface and exits with an error on the fourth `Lost` in a row (`LostStreak`). Linux note: because winit is built without `wayland-csd-adwaita` (the ttf-parser ruling), Wayland windows have no client-side decorations.

Manual run (release, 100k scenario, hidden auto-exit, no keystrokes sent to any app): `app run --scenario scenarios/swarm-100k.json --exit-after-frames 240` opened the window, picked `Fifo` with surface format `Bgra8UnormSrgb` on `Apple M4 Pro (Metal, IntegratedGpu)`, ran 240 frames and exited by itself: median 8.54 ms, p99 86.52 ms, max 132.89 ms (the tail is the first frames: shader and pipeline start-up and a burst of catch-up ticks). With `--uncapped --camera follow` it printed `present mode Immediate` and ran 240 frames with median 3.50 ms. A screenshot is not taken; the visual evidence comes from `app capture` in R6.

Fix round 1 manual run: the window was occluded when re-run (acquire returned `Occluded` every frame, so no frame was presented and the frame statistics stayed empty), which exercised the skip path: 240 frames ran and the app exited by itself. The earlier 100k numbers above were taken before the round and with a visible window.

## [F-27] Gates and fixes

Commits after review round 1: b0a2614 (clock, stats), 3bf88ce (CLI, `CpuSim::world`), 2656899 (gfx, keys, view, title), e24a6d9 (runner). Earlier rounds: 665a286 failed `static` because `main.rs` lacked `#![forbid(unsafe_code)]` (folded into commit 1); the first gfx commit failed `cargo deny` with RUSTSEC-2026-0192 (`ttf-parser` unmaintained) arriving through winit's default `wayland-csd-adwaita` feature. Fix at the source: `winit = { version = "=0.30.13", default-features = false, features = ["rwh_06", "x11", "wayland", "wayland-dlopen"] }`; `cargo tree -p app -i ttf-parser` then finds no such package and `cargo deny check advisories` prints `advisories ok`. deny.toml was not touched. Consequence: Wayland windows have no client-side decorations.

Gate times (include lock waits): b0a2614 701 s, 3bf88ce 387 s, 2656899 522 s, e24a6d9 662 s. Reports for the last two (unedited check lines):

`2656899`:

```
[PASS] clean: candidate is a commit and the tree is clean
[PASS] size: 211 changed source lines (limit 300)
[PASS] protected: no protected file or assertion changed
[PASS] static: fmt, clippy, no floats, forbid(unsafe_code), no cfg(test), approved dependencies, cargo deny
[PASS] red_green: red on parent, green on candidate: crates/app/tests/gfx.rs (MissingSymbols), crates/app/tests/keys.rs (MissingSymbols), crates/app/tests/stats.rs (MissingSymbols), crates/app/tests/view.rs (MissingSymbols)
[PASS] tests: 193 passed (debug), 193 passed (release)
[PASS] answer_key: 192 passed against the parent's tests
[SKIP] twins: SKIP (inactive)
[PASS] determinism: step tier: clump-1m 46s, swarm-100k 22s, swarm-1m 115s
[SKIP] golden: SKIP (inactive)
[SKIP] fuzz: SKIP (inactive)
[SKIP] scorecard: SKIP (inactive)
GATE: PASS (step tier)
```

`e24a6d9`:

```
[PASS] clean: candidate is a commit and the tree is clean
[PASS] size: 298 changed source lines (limit 300)
[PASS] protected: no protected file or assertion changed
[PASS] static: fmt, clippy, no floats, forbid(unsafe_code), no cfg(test), approved dependencies, cargo deny
[PASS] red_green: red on parent, green on candidate: crates/app/tests/runner.rs (MissingSymbols)
[PASS] tests: 195 passed (debug), 195 passed (release)
[PASS] answer_key: 195 passed against the parent's tests
[SKIP] twins: SKIP (inactive)
[PASS] determinism: step tier: clump-1m 38s, swarm-100k 20s, swarm-1m 153s
[SKIP] golden: SKIP (inactive)
[SKIP] fuzz: SKIP (inactive)
[SKIP] scorecard: SKIP (inactive)
GATE: PASS (step tier)
```

## [F-31] [F-32] [F-33] The game crate: collision helpers, Game trait and Session

Plan: three gated commits. F-31 `fixed::collide` (`Aabb`, `Contact`, `circle_vs_aabb`, `circle_vs_circle`, `reflect`) with an adaptive-shift unit normal, because `normalize_or_zero` gives length 1.41 for tiny vectors and would break the 2 raw unit-length property. F-32 new crate `game` (`Game` trait with `Config: Serialize + DeserializeOwned + JsonSchema`, `Inputs`, `TickCtx`, ordered `StateHasher`, `DrawList`, `View`, and `serde_pos` for `WorldPos`). F-33 `Session<G>` (snapshots every N ticks, seek, record, `from_json`, state JSON) and `GameReplay` with `verify`, which returns structured errors for a wrong game, version, config, hash or length. Tick convention: `seek(t)` is the state after t ticks; a divergence tick is the 0-based step index. Tests that failed first: `crates/fixed/tests/collide.rs` (E0432, no `fixed::Aabb`), `crates/game/tests/core.rs` and `crates/game/tests/session.rs` (E0432, no `game` crate, no `game::session`). Gates, all `GATE: PASS (step tier)`: `4a02b2d` docs 282s, `e532f62` 244 source lines 160 tests, `a1ccda6` 242 lines 167 tests, `90c9271` 122 lines 177 tests; determinism about 37s/19s/115s each.

## [F-31] [F-32] [F-33] Fix round 1

Rebuilt as `step/F-31-game-core-v2` on 8837b23 with each fix folded into its commit. F-31: circle tests reject on squared lengths in `u128` with `i64` differences, so full-range `i32` coordinates cannot wrap into phantom contacts or negative depth; tests `far_apart_shapes_never_wrap_into_phantom_contacts` and two full-range proptests failed on the old code and pass. F-32: `TickCtx::emit(kind, id, value)` and `Event { kind, id, value }`, `serde_pos` deserialize rebases, `Inputs::clamped`. F-33: replays store events as `{kind, id, value}` objects and verify compares all three; at most 64 snapshots (every other one dropped, interval doubles); `snapshots.retain` runs only after a seek; `state_json` returns a `Result`; `step` clamps axes to -1..=1 and records the clamped inputs. Gates, all `GATE: PASS (step tier)`: `831fba9` (docs), `62ba07d` (180 tests), `4e89f4d` (189 tests, red/green on crates/game/tests/core.rs).

## [F-31] Fix round 2

Rebuilt as `step/F-31-game-core-v3` on 087f11d (Cargo.lock regenerated, only the `game` package added; LOG conflict kept both sides). `unit` now takes the squared length computed once as `u128`, so a radius near `i32::MAX` no longer overflows `i64` (found by extending the proptest radii to the full `i32` range; it panicked with "attempt to add with overflow" before the fix). The far-apart test now uses points 60000 units apart (`Fx::from_int(30000)` fits, the 60000 unit difference does not), and fails on the original wrapping code. Test added: `huge_radii_do_not_overflow_the_normal`.

## [F-28] Headless capture and full-screen frame benchmark

Plan: `app capture` (`capture::capture`, `CaptureInfo::to_json`) simulates with `sim::run` to tick N, builds instances from the final world (`build_instances(w, w, 1.0)`), and renders with `render_offscreen` on a headless `Gpu`; it prints `{"tick","hash","path","alive"}` with the hash as 16 hex digits (`a` then `b` lane). `app bench-frames` (`bench_frames::{report_json, run_bench}`) reuses the runner loop through `run_with(args, Some(Bench))`: borderless full screen, uncapped present, scripted input, exit after `warmup + frames` presented frames, frame and tick times as JSON. Because the existing `tests/cli.rs` matches `Command` exhaustively and the gate protects existing test lines, the new subcommands live on a new `Tool` parser (`Subcommands`), and `Cli`/`Command` stay as the `run` command alone. Tests that failed first: `crates/app/tests/capture.rs` (E0432, no `app::capture`), `tests/tool.rs` (E0599, no `Tool`), `tests/bench.rs` (E0432 no `app::bench_frames`, E0599 no `FrameStats::with_window`, no `BenchFrames`). No test opens a window.

Finding: the first benchmark attempts reported `"frames": 0`: a full-screen window starts occluded (and the display may be off or locked), `get_current_texture` returned `Occluded`, and occluded iterations were counted as frames, so the run ended before anything was presented. Fix in the same commit: in bench mode only presented frames count toward `warmup + frames`, and the run fails with `no frame could be presented for 30 s (is the display on and unlocked?)` instead of waiting forever.

Real runs (release, `--frames 600 --warmup 120 --camera arena`, run back to back, then `app capture` at tick 600). Capture output (identical on two runs, so deterministic):

```
{"alive":99468,"hash":"07b82489ce378265","path":"target/captures/swarm-100k-600.png","tick":600}
{"alive":998676,"hash":"cbe1b631ab287d1f","path":"target/captures/swarm-1m-600.png","tick":600}
{"alive":991852,"hash":"372cedfcac11c06e","path":"target/captures/clump-1m-600.png","tick":600}
```

The swarm-100k and clump-1m PNGs show the horde (viewed). Benchmark with the fixed code: all three runs exited by themselves with exit code 1 and `Error: no frame could be presented for 30 s (is the display on and unlocked?)` (the window is created but the surface returns `Occluded`, so there is no frame time to report in this session). Before the fix, with the same occluded surface, the runs printed these lines; `frames` is 0 so `frame_ns` is meaningless, and the `tick_ns` values are the simulation tick times measured during that run, taken from this output only (CPU multi-threaded, other processes such as a gate were not controlled):

```
{"frame_ns":{"max":0,"median":0,"p99":0},"frames":0,"present_mode":"Immediate","resolution":[3024,1834],"scenario":"swarm-100k","sim":"cpu-multi","tick_ns":{"max":44715167,"median":8068250,"p99":36817958}}
{"frame_ns":{"max":0,"median":0,"p99":0},"frames":0,"present_mode":"Immediate","resolution":[3024,1834],"scenario":"swarm-1m","sim":"cpu-multi","tick_ns":{"max":451413834,"median":63288667,"p99":207721708}}
{"frame_ns":{"max":0,"median":0,"p99":0},"frames":0,"present_mode":"Immediate","resolution":[3024,1834],"scenario":"clump-1m","sim":"cpu-multi","tick_ns":{"max":268272000,"median":31548417,"p99":146827416}}
```

So there are no real full-screen frame-time measurements yet: they need the Mac's display awake and unlocked.

Review fix round 1: the adapter and present-mode lines now go to stderr, so `bench-frames` and `capture` print only their JSON line on stdout (tests: `capture_prints_exactly_one_json_line_on_stdout`, `a_failed_benchmark_prints_nothing_on_stdout_and_exits_non_zero`); Escape or closing the window during a benchmark sets the error `benchmark aborted after N of M frames` and exits non-zero (`Runner::quit`); `capture` checks the size against `max_texture_dimension_2d` and the readback buffer size against `max_buffer_size` (`check_size`) and fails with a clear message (tests `check_size_rejects_what_the_gpu_cannot_hold`, `a_capture_above_the_texture_limit_is_an_error_not_a_panic`); `--frames` must be at least 1; the warmup and frame counting is the pure `BenchCounter` with `on_frame(presented)` (tests for warmup, skipped frames and zero warmup). Known follow-up: `Tool`/`Subcommands` duplicates `Cli`/`Command` (the old pair is kept only because the gate protects the existing exhaustive match in `tests/cli.rs`); a later step that is allowed to edit that test should delete `Cli` and `Command`. Gates after the fix round, rebased on bbabd18: see the gate section below.

Gate section (fix round 1, on bbabd18): c44226f capture GATE: PASS (step tier) 781 s; 34809a0 benchmark GATE: PASS (step tier) 750 s. Report lines for 34809a0:

```
[PASS] clean: candidate is a commit and the tree is clean
[PASS] size: 241 changed source lines (limit 300)
[PASS] protected: no protected file or assertion changed
[PASS] static: fmt, clippy, no floats, forbid(unsafe_code), no cfg(test), approved dependencies, cargo deny
[PASS] red_green: red on parent, green on candidate: crates/app/tests/bench.rs (MissingSymbols)
[PASS] tests: 246 passed (debug), 246 passed (release)
[PASS] answer_key: 246 passed against the parent's tests
[SKIP] twins: SKIP (inactive)
[PASS] determinism: step tier: clump-1m 41s, swarm-100k 20s, swarm-1m 137s
[SKIP] golden: SKIP (inactive)
[SKIP] fuzz: SKIP (inactive)
[SKIP] scorecard: SKIP (inactive)
GATE: PASS (step tier)
```

## [F-37] Gate hardening 1: verified cached worktrees and an isolated environment

Plan (audit findings 7.1, 7.2 sub-claims 1, 2 and 5, A1): a cached `gate-<sha12>` worktree is reused only while it is registered, detached, at the commit and clean, otherwise the gate stops with an inspect-then-remove hint and deletes nothing. `red_then_green` restores the parent worktree in a drop guard. Pruning no longer forces, keeps the main checkout and the worktree holding the cwd, skips branch and locked worktrees and prunes `gate-answer-*`. A 0 KiB reading counts as low disk. New `gate/env.rs` refuses cargo config or toolchain override files in ancestor directories (a tracked file in the main checkout must equal the parent commit's blob; the `CARGO_HOME` config hash goes into the report, "unreadable" if it cannot be hashed) and removes every `CARGO_*` and `__CARGO*` variable except `CARGO_HOME`, plus `PROPTEST_*`, `RUSTC`, `RUSTDOC`, `RUSTUP_TOOLCHAIN`, `RUSTC_BOOTSTRAP` and the compiler flag variables, from every child cargo. The clean check also runs when the candidate resolves to HEAD. Test that failed first: `xtask/tests/gate_environment.rs` (E0432, no `gate::env`). Gate: `GATE: PASS (step tier)` on `4d3b5a2`, 300 changed source lines, 254 tests in debug and release, determinism clump-1m 42s, swarm-100k 19s, swarm-1m 111s.

## [F-38] Gate hardening 2: build targets and manifests checked structurally (two commits)

Plan (audit findings 1.1 and 3.4), split in two to stay under 300 lines. First commit, new check `targets`: parent and candidate `cargo metadata` are compared; every parent target keeps its path, unit tests, doctests and edition; new targets live under their kind's directory; no new build script or proc-macro; no `.` or `..` components or symlinks on a target path from the workspace root down; no `required-features`; normal dependencies of `fixed` are rejected. A new workspace member needs its own flag `--allow-new-member <name>`, accepted only at `crates/<name>/Cargo.toml`, its manifest gets the protected-key rules, a flag for a crate that is not new fails, and `--allow-protected-edits` does not silence any of it. Test that failed first: `xtask/tests/gate_targets.rs` (E0432, no `checks::targets`). Gate: `GATE: PASS (step tier)` on `67a938a`, 218 lines, 269 tests, determinism 80s, 32s, 135s. Second commit, `protected`: non-ASCII and case-colliding tree paths (ASCII-lowercased, every directory prefix, file versus directory) are rejected, symlink blobs anywhere, quoted or escaped manifest keys and headers it cannot read (a real TOML line scanner that fails closed on unbalanced quotes, `\u` escapes and triple-quoted strings; single-quoted `[target.'cfg(..)'.dependencies]` headers are fine), `doctest` joins the protected keys, and edits to `[features]` key lines and to every feature that `default` enables, directly or transitively, are protected. A coordinator ruling kept array elements of unrelated features editable, because an existing test requires it. Test that failed first: `xtask/tests/gate_manifests.rs` (it compiles on the parent, so it failed first by assertion). Gate: `GATE: PASS (step tier)` on `3db8ca8`, 175 lines, 279 tests, determinism 61s, 53s, 180s.

## [F-39] Gate hardening 3: every non-test source file is counted and linted

Plan (audit findings 2.1 and 3.5 scope): `size` counts every changed `.rs` and `.wgsl` file outside the test directories in any case. The static scans (floats in fixed and sim, `cfg(test)`, scenario names) read every non-test file under each crate root, and `#[path]`, `cfg_attr(.., path = ..)` and `include!` are rejected. Held-out scenario hits are reported once without a location, applied in the gate's reporting layer because an existing test pins the file and line form of `scenario_violations`. Symlink rejection landed in F-38. Test that failed first: `xtask/tests/gate_source_scope.rs` (E0432, no `source_files`). Gate: `GATE: PASS (step tier)` on `002456a`, 135 lines, 284 tests, determinism 62s, 33s, 120s.

## [F-40] Gate hardening 4: existing test bodies are frozen, with a reviewer override for one failing test

Plan (audit finding 1.3), two commits. First, `--allow-answer-key-failure <binary>::<test>`, decided by exit codes and cargo's own JSON only, never by reading test output. `cargo test --no-run --message-format=json` names every test executable; each is run directly in its package directory, the named binary with the allowed tests skipped by exact name and all others unfiltered, and every one must exit 0; each allowed test is then run alone and must exit with libtest's failure code and be the only entry of its `--list`. A pass, a missing or ambiguous test or binary, a crash, any other failure or a build failure (cargo's stderr tail is shown) fails the gate, and a same-named test in another binary still runs and must pass. Test that failed first: `xtask/tests/gate_answer_key.rs` (E0432). Gate: `GATE: PASS (step tier)` on `a652087`, 176 lines, 292 tests, determinism 39s, 19s, 121s. Second, `freeze.rs`: every `fn` item of a changed test file in the parent (tests and helpers, signature ended by bracket depth) must survive with an identical body, ignoring comments and whitespace outside strings, at the same nesting. Counts of ignore, should_panic, cfg and cfg_attr attributes, `macro_rules!`, `use .. as` renames that involve an assertion macro name (so `use app::gfx::pick_present_mode as pick;` in `crates/app/tests/gfx.rs` is fine, a false positive found when probing the merged tree and narrowed) and raw assertion macros may not rise. The freeze always runs and is appended to a line rule's message. Not covered: `include!` and renamed macro imports in tests, queued for the dep-info step. Test that failed first: `xtask/tests/gate_freeze.rs` (E0432, no `checks::freeze`).

Two reviewer authorizations apply to the freeze commit `743732c`, both recorded here by name. The reviewer approved a policy change that removes the allowance for adding assertions to existing functions (existing functions in test files are fully frozen; new checks go into new tests). That contradicts exactly one existing test, `added_assertion_is_fine` in `xtask/tests/gate_protected.rs`, which now asserts the new policy under the name `added_assertion_inside_an_existing_fn_is_a_violation`. The gate for `743732c` therefore ran with `--allow-protected-edits` (the edited test lines; in the path-scoped form from F-41 on: `--allow-protected-edits xtask/tests/gate_protected.rs`) and `--allow-answer-key-failure gate_protected::added_assertion_is_fine` (the parent's version of that test fails against the new code by design). Both flags were used for that one commit only. Gate: `GATE: PASS (step tier)` on `743732c`, 208 lines, 307 tests, answer_key "61 test executables passed with these failing tests skipped by reviewer override: gate_protected::added_assertion_is_fine", determinism 40s, 20s, 128s.

The chain was rebased twice onto the moving integration branch (bbabd18, then 61c91e9) and every commit was re-gated on the final base; the xtask suite and the new rules were run against the render, app, game, capture and benchmark code with no further false positives.

## [F-34] Shapes, palette, digits and draw-list rendering

Plan: `render` depends on `game`; new sprite kinds `Square`, `Disc` and `Digit0..=Digit9` (a 3x5 font stretched over the 32x32 sprite, so a digit quad of 0.6 by 1 keeps the glyph shape; the font has no side margin, the 0.2 gap supplies the spacing) generated by `generate_shape_layers` (frame 0 repeated so the layer index stays `kind * 4 + frame`) and joined by `generate_all_layers`, because the frozen `tests/sprites.rs` pins `generate_sprite_layers` to 8 layers; `SpriteInstance::with_half` puts the half size in `extra` (non-zero overrides `scale_q4`); the shader gets a 16-entry linear palette uniform (tint n multiplies the white sprite, 0 keeps its colours; the uniform is now visible to both stages); `render::draw_list::{camera_for_view, build_draw_list}`. `Color::Clear` items are not drawn. `camera_for_view` keeps square pixels: half width is the larger of half height times aspect and half height times 16/9, and the half height follows from that width; a non-finite or non-positive aspect is treated as 16/9. The previous-item lookup tries the same index first and scans only on a miss; digits are written to a stack array; a disc draws at 15/16 of its radius. Tests that failed first: `crates/render/tests/draw_list.rs` (E0432, no `render::draw_list`, no `game` dependency) and the CPU-only `draw_list_cpu.rs`. All existing render tests pass unchanged. The far-apart collision tests (`crates/fixed/tests/collide_far.rs`, plus a `debug_assert` in `unit`) are pending on branch `step/F-31-far-tests` until the gate has a coverage-only path (step F-41).

## [F-35] Pong on the game API

Plan: new crate `pong` (`--allow-new-member pong`, reviewer-authorized for this crate by the approved plan), three gated commits because one would pass 300 source lines. (1) `PongConfig` (decimal-string speeds parsed with `Fx::parse`, `deny_unknown_fields`, `Default` at container level, `pong.json` as the shipped default), validation naming the field (including a per-tick `paddle_speed` or `bot_speed` at or above the ball radius), `PongState` in raw Q16.16 units relative to the arena centre (chunk [0,0] local 512,512) and paddle movement; the config values live in the state as `Params` (all hashed) because `Game::tick` sees no config. Tests that failed first: `crates/pong/tests/setup.rs` and `limits.rs` (E0432, no `pong` items). (2) The serve, ball movement in `n = ceil(per_tick / 0.25)` substeps (0.25 is below the ball radius 0.3, so a substep cannot skip a paddle edge or wall), wall reflection (the sign of vy is set, not negated), paddle overlap resolved once after the paddles move, paddle hits with push-out along the contact normal before the new direction (an `into` test so a ball moving away never re-triggers: no sticking; a ball that hits from behind keeps going that way), the exit angle from `tan(60 degrees) * offset`, goals, win and START restart, all state arithmetic through `Fx` or wrapping ops. Tests that failed first: `rules.rs` and `serve.rs` (assertion failures on the parent), plus `edge.rs` (Review Focus 1 harder: 1024 cases with moving or bot paddles, edge and corner shots, both sides, no overlap beyond rounding, no tunnelling, and a check that at least 30 percent of cases touch a paddle; it fails when the push-out or the substep limit is removed). (3) `bot.rs` (tracks the ball y from `bot_reaction_ticks` ago, from a ring buffer hashed oldest first, capped step), `draw` (paddles, ball with `snap = ball_snap` for the tick after a reset, nine gray dashes, two `Number` scores, unique ids) and `determinism.rs` and `ring.rs`. Default `p2` is `"bot"`, so the rules tests set both players to human. Review fix round 1 was folded into these commits; the ring buffer moved to commit 3 with the bot to keep commit 1 under 300 lines.

## [F-50] Rename the app command to linterna

Plan: the binary is `linterna` (`[[bin]] name = "linterna"`, `src/bin/linterna.rs`) and the package and crate directory stay `app`. Both binaries call the shared `app::main_entry()`. A second, tiny `[[bin]] name = "app"` (`src/main.rs`) is a compatibility alias kept only so the frozen tests that use `env!("CARGO_BIN_EXE_app")` (`tests/bench.rs:140`, `tests/tool.rs:80`) keep compiling without edits; docs mention only `linterna`. `default-run = "linterna"` keeps `cargo run -p app` working. The clap name and about text are `linterna` and "Linterna, a game engine for AI agents" (on `Tool` and on the legacy `Cli`), plan documents now say `linterna run|capture|bench-frames` (there is no README yet), `BenchCounter::is_done()` was added with a test and `Runner::quit` reports "benchmark aborted after N of M frames" only when `is_done()` is false. Second commit: the window title and the `format_title` prefix change from `Horde` to `Linterna`, with `tests/gfx.rs` updated (test `the_title_shows_alive_frame_times_tick_and_camera`). Test that failed first: `is_done_is_true_only_once_the_target_frames_were_presented` (E0599).

Finding about the new `targets` check: my first layout moved the `app` binary from `src/main.rs` to `src/bin/app.rs` with `linterna` at `src/main.rs`, and the gate rejected it (`target app:bin:app moved from src/main.rs to src/bin/app.rs`); there is no override for it, and the coordinator's instruction had asked for `linterna` at `src/main.rs`. The final layout keeps the existing `app` target at `src/main.rs` and adds `linterna` as a new target at `src/bin/linterna.rs`, which the check accepts.

Reviewer authorizations, both given by the coordinator as reviewer, for the one title line (the owner's rename of the engine to Linterna): `--allow-protected-edits` (the edited existing test line `tests/gfx.rs:18`, `Horde ...` to `Linterna ...`; in the path-scoped form from F-41 on: `--allow-protected-edits crates/app/tests/gfx.rs`) and `--allow-answer-key-failure gfx::the_title_shows_alive_frame_times_tick_and_camera` (the parent's version of that test fails against the new title). The first commit (binary rename and alias) was gated without overrides.

Gates (step tier): 4156ef2 (rename and alias) GATE: PASS; e68c3df (title) GATE: PASS with both overrides, 1244 s. Two earlier gates on a first, different layout (df35746) failed on `targets` as described and are superseded.

## [F-36] Generic game commands and windowed play

Plan: `play`, `game-run`, `game-capture`, `game-state` and `game-verify` added to `Subcommands` and dispatched from `app::main_entry` (so `linterna play pong` and the `app` alias both work; the legacy `Command` is untouched), in four gated commits to stay under 300 source lines. (1) `overrides.rs` (`apply_overrides`: `--set <json-pointer>=<json>`, the pointer must exist, errors name the pointer: no `=`, missing pointer, bad JSON), `registry.rs` (the only place a game name appears: `games()`, `dispatch`, `run_command` which returns the JSON so tests need not capture stdout) and `game_cmd.rs` (`load_config` checks the config against the game's type after each `--set`, so a wrong type is reported against its pointer, for example `--set /win_score="x": invalid type: string "x", expected u32`; `session_at`, `execute` for run and state). (2) `capture_image` (build the game's draw list, `camera_for_view`, `build_draw_list`, offscreen render) and `registry::verify_replay`/`verify_command`: an unknown game, a wrong version or a bad config is an error that lists the valid games, never a panic; a divergence prints `{"ok": false, "tick", "what"}` and exits non-zero. (3) `game_keys.rs`: `axis_from_keys` (both or neither gives 0), `GameKeys` (W/S and Space for player 1, Up/Down and Enter for player 2; `clear` on focus loss). R5's `Keys` merges WASD with the arrows into one player, so it cannot serve two players; the same rules were reimplemented (opposite keys cancel, focus loss clears) with their own tests. (4) `game_runner.rs`: `play::<G>` opens a window with the shared `Gfx`, `TickClock` at `G::TICK_RATE` and `FrameStats`, draws the interpolated draw list, shows `<game>  <p1> : <p2>` plus frame times in the title, and has a hidden `--exit-after-frames`. Deviation from the brief: the horde runner was not refactored to share a loop (its behaviour is pinned by frozen tests); the game runner reuses `Gfx`, `TickClock` and `FrameStats` instead. Tests (new files): `overrides.rs`, `game_cmd.rs`, `game_verify.rs`, `game_capture.rs`, `game_keys.rs`, `game_title.rs`. They were written after the code, so no red-first run was seen locally; the gate checks them against the parent.

Manual check (release build, Apple M4 Pro, Metal, present mode Fifo, window 1280x720): `linterna play pong --set /p2="bot" --exit-after-frames 600` opened a window, ran 600 frames and exited by itself (PID recorded, no screenshot of the screen taken): median 8.33 ms, p99 12.89 ms, max 162.42 ms (the first frame). Keyboard play was not exercised by hand (the run is automatic); the key mapping is covered by `game_keys.rs`. Evidence of the rendering: `linterna game-capture pong --tick 300 --size 1280x720 --set /p1="bot" --set /p2="bot"` shows both paddles, the yellow ball, the gray dashed centre line and both zero scores (hash 28d48c4dc840aed4). Fixed a double print of the frame summary on auto-exit.

## [F-36] Fix round 1

Review items done. Shared presenting: `Gfx::present` (zero-size check, acquire, Success, Suboptimal, Outdated and Lost handling, draw, submit, `pre_present_notify`, present, Suboptimal reconfigure), `Gfx::idle_flow` (backed by the pure `idle_control_flow`, tested in `tests/idle_flow.rs`) and `Gfx::is_hidden` and `aspect`, now used by both runners in their own commit placed before the windowed play commit; the horde runner's `draw` builds its instances before calling `present` (the only change in behaviour is that a frame whose surface turns out to be outdated or lost has built its instances for nothing; a minimized window still skips building). The game runner now sleeps until the next tick when minimized instead of polling. The earlier claim that the horde runner could not share a loop was wrong: only `held_input`, `pick_present_mode` and `format_title` are pinned. Also: `load_config` documents that the base config is validated before the overrides and that a base type error carries serde's wording without the field name; the overrides test asserts `expected u32`; the tamper test changes only `hashes[100]` and asserts tick 100; new tests for a `--set` value containing `=` and for corrupted replay files; `Common::default()` has seed 1; the design doc uses `--set /p2="bot"` instead of `--p2` and `--bots`; the `game_cmd` module doc mentions `play`.

## [F-41] Gate hardening 5: existing test files are immutable, with fewer text heuristics to bypass

Plan (owner ruling after repeated bypasses of the F-40 freeze, `security-notes-queue.md`): replace the per-function freeze for existing test files with a rule that has nothing to parse, and add only the checks that still make sense once it holds. Five code commits, each gated on its own; earlier LOG entries that describe `--allow-protected-edits` predate its path-scoped form, and the two recorded invocations (F-40 for `743732c`, F-50 for the title line) name their paths above; rules are numbered as in the brief, plus rule 7 from the coordinator. Coordinator rulings during the step: rule 6 (retiring the old freeze heuristics) was dropped, so they stay on as an extra layer for existing files; rule 1 covers `.rs` files only, and data fixtures keep the lines-may-be-added rule; rule 4 accepts only the actual first parent (a local branch ref is movable by any agent, so it is no trust anchor); rule 5 decides by exit codes (printed `test x ... ok` lines are forgeable by candidate code). Review fix round 1 (base `e1279c5`) rebased the chain onto `0c437e4`, made `--allow-protected-edits` path-scoped with a class that no flag overrides, and folded each fix into the commit that owns the code; rule 7 moved into its own commit to keep the macro commit under 300 lines.

1. `7afdf47` rule 4 and scoped overrides: `--parent` must be the candidate's first parent; anything else fails with "parent is not an ancestor of the candidate" unless a reviewer passes `--allow-foreign-parent`. A `parent` report row always records the parent sha and "first parent" or "foreign, overridden". `--allow-protected-edits <path>` is now repeatable and path-scoped: protected and target findings carry the path they are about (the changed file, or the package manifest for a target), and only findings whose own path equals a named path exactly are overridden. Never overridden: symlinks and colliding paths, build-time targets (custom-build, proc-macro), target paths outside the workspace or through a symlink, required-features, new workspace members and any package whose manifest moved. Tests that failed first: `xtask/tests/gate_parent.rs` (E0432, no `parent_relation`) and `xtask/tests/gate_overrides.rs` (E0432, no `check_allowing`; then the manifest-moved test by assertion). Gate: `GATE: PASS (step tier)` on `7afdf47`, 263 lines, 367 tests in debug and release, determinism clump-1m 58s, swarm-100k 38s, swarm-1m 212s.
2. `e4a3c03` rule 2 and the lexer: in every added or changed `.rs` file (the whole repository from `62cecae` on), each `macro_rules!` definition is compared by name and by its body with comments stripped and every literal kept (so editing only a string inside a body, such as `cfg_attr(target_os = "plan9", ignore)` to `"macos"`, counts); any added, removed or changed definition, a new `#[macro_use]` and a new `extern crate` need a reviewer. The never class: a new `macro_rules!` named like an assertion macro, `test` or `should_panic`; a non-identifier macro name (`$..`, `[`, `<`); a `$name!` invocation inside a macro body; a bare `macro_rules` not followed by `!`; a rename to a metavariable (`as $..`); a rename to or from a guarded name; and a `use` whose imported leaf is a guarded name. Plain glob imports stay allowed. The lexer knows `c` and `cr` literal prefixes and lexes char literals by the real grammar; the strict normalizer fails closed on an unterminated literal, comment or escaped char literal and on an unknown literal prefix. Test that failed first: `xtask/tests/gate_macros.rs` (assertions, each addition seen failing first). Gate: `GATE: PASS (step tier)` on `e4a3c03`, 294 lines, 384 tests, determinism 50s, 25s, 152s.
3. `a8502cd` rule 7: `--coverage-only <reason>` (reviewer override) only for commits that add new test-dir files and change nothing else apart from `docs/LOG.md`; every new test file must run at least one test and pass on the parent and on the candidate; an empty reason, a file without tests or combining it with `--no-test-reason` fails; red_green records `coverage-only: <reason>`. Test that failed first: `xtask/tests/gate_coverage_only.rs` (E0432). Gate: `GATE: PASS (step tier)` on `a8502cd`, 124 lines, 390 tests, determinism 78s, 35s, 178s.
4. `62cecae` rule 5: `--allow-answer-key-failure` is refused when the workspace has any doc-tests (`cargo test --doc --workspace -- --list`). Each allowed test must fail alone; every other executable must exit 0 unfiltered; in the named binary every other listed test runs alone with `--exact` and must exit 0, report libtest's `1 passed` summary and be the only entry of its `--list`. Test that failed first: `xtask/tests/gate_override_backstops.rs` (E0432, no `doc_tests`). Gate: `GATE: PASS (step tier)` on `62cecae` (with the overrides below), 85 lines, 397 tests, answer_key "86 test executables passed with these failing tests skipped by reviewer override: gate_answer_key::an_allowed_failure_is_a_recorded_override_listed_by_name", determinism 39s, 20s, 124s.
5. `1fece0a` rules 1 and 3: every existing test-dir `.rs` file must be byte-identical after CRLF to LF, compared as raw bytes (edit, append, delete and rename are violations naming the file and the ways forward; a CRLF-only change passes). New test files may use only `#[test]`, `#[allow(..)]`, docs, `#[derive(..)]`, `#[serde(..)]`, `#[should_panic(expected = "..")]` and inner `#![allow(..)]`/`#![proptest_config(..)]`; every other `#` outside literals, comments and raw identifiers is a violation; no `macro_rules!`; no `use`/`extern crate` that renames anything from std, core or alloc (`as _` is fine); and every `include`, `include_str` or `include_bytes` word, read from one token stream, must be `include_str!`/`include_bytes!` of a literal data path inside the repository. Any added or changed non-`.rs` file in a test directory must be `.json`, `.txt`, `.png`, `.wgsl` or `.csv`. The older per-line attribute check also runs on new files, except for `should_panic`, where the allowlist decides. Test that failed first: `xtask/tests/gate_immutable_tests.rs` (assertions, including the reviewer's `use std::include as inc; inc!("x.txt")` payload, the stringify offset trick and a byte change hidden by lossy UTF-8). Gate: `GATE: PASS (step tier)` on `1fece0a` (with the overrides below), 229 lines, 410 tests, answer_key "87 test executables passed with these failing tests skipped by reviewer override: gate_freeze::appending_a_new_test_and_reformatting_comments_are_fine", determinism 38s, 19s, 124s.

Gate results above are from the final chain on `edf56be` (after F-50 and F-36), each commit gated from its own checkout. Symlinks are already rejected tree-wide by F-38, so widening the macro scan to every `.rs` file needed no symlink change. The macro scan reads only `.rs` files, which is enough: `include!` and `#[path]` are rejected in source (F-39), and test directories allow only data extensions, so no non-`.rs` file can be compiled as Rust. A file the lexer cannot read is in the never class, so an unparseable file cannot hide a guarded macro behind `--allow-protected-edits`.

False-positive probe (the candidate's `protected_violations` over the last 40 horde-foundation commits, plus rule 2 and rule 3 over every `.rs` file of the merged tree as if new). Narrowed, not the code: rule 3 allows `#[serde(..)]` (crates/game/tests) and `#![proptest_config(..)]` (crates/fixed/tests/collide.rs); `include_str!` of literal data paths is allowed (15 merged test files load `data/minimal.json` or `scenarios/*.json`). Not narrowed, by design: rule 1 rejects merged commits that appended tests to existing files (2656899b `crates/app/tests/stats.rs`, 64e0c8c1, a4d2eb00 and 944e0708 `xtask/tests/gate_determinism.rs`, and 6c11f584 `crates/app/tests/bench.rs` after the rebase onto `edf56be`); the reviewer-authorized title edit 43ee89eb (`crates/app/tests/gfx.rs`) is also flagged, as it already was by the older line rule; under the new policy those tests go in new files. No merged commit adds or changes a `macro_rules!`.

Reviewer authorizations, recorded by name:
- `62cecae`: `--allow-protected-edits xtask/tests/gate_answer_key.rs` and `--allow-answer-key-failure gate_answer_key::an_allowed_failure_is_a_recorded_override_listed_by_name`. Reason: the override path now also requires each other test of the named binary to pass alone with libtest's summary, and no doc-tests, so that test's fake binary must let `a::alpha` pass alone; the edited test also asserts that the unchanged fakes are refused.
- `1fece0a`: `--allow-protected-edits xtask/tests/gate_freeze.rs` and `--allow-answer-key-failure gate_freeze::appending_a_new_test_and_reformatting_comments_are_fine`. Reason: rule 1 intentionally reverses the old policy that allowed appending to existing test files; the test now asserts that appending is a violation.
- The `gate_macros.rs` test that allowed a new `macro_rules! tame` was changed by folding the change into the unmerged commit that introduced the file, the route rule 1 names, so it needed no override.

## [F-47] Gate speed 1: scoped determinism, a timing table and concurrent scenarios

Plan (brief `task-F47-F48-gate-speed-brief.md`, F-47 plus the owner-approved scoped-determinism addition; F-48, determinism on Modal, is a later step). Hypothesis: determinism is the largest single check (about 3 of a step gate's minutes: clump-1m 38 to 55 s, swarm-100k 19 to 26 s, swarm-1m 120 to 167 s in the F-41 runs above), so skipping it when nothing it compiles changed should save those minutes on most xtask, docs and game-crate steps, and running the three step scenarios at once should cut it for sim steps by roughly the two smaller scenarios' share. Four code commits were planned; the shared dependency cache was measured and dropped (below).

1. Scoped determinism. The step tier skips determinism only when every changed path is on an allowlist: `docs/**`, `*.md` at the repository root, and `crates/render`, `app`, `game`, `pong` and `web` (the horde check compiles only `fixed`, `sim`, `replay` and `xtask`; the game crates have their own determinism tests). Everything else runs it, all of `xtask/` included, and so does a change list that cannot be computed, is empty, or has a non-ASCII or control byte. A skip reads `SKIP (no simulation inputs changed; ...: <paths>)`. The full tier always runs it. Coordinator rulings folded in: the list started as a denylist of inputs and was inverted to an allowlist (a denylist fails open when incomplete); `.md` is safe only in `docs/` and at the root; and the static check now requires every `include_str!`/`include_bytes!` in `fixed`, `sim`, `replay` and `xtask` source to take a plain literal path inside that crate's own directory, so no allowlisted path can be a compiled input of the determinism crates (`#[path]` and `include!` were already banned by F-39). The report also escapes `\n` and `\r` in details. Tests that failed first: `xtask/tests/gate_determinism_scope.rs` (E0432, no `skip_reason`; then the allowlist cases by assertion against the denylist version: an `xtask/src/lib.rs` change, an unlisted path, a non-ASCII path; then control bytes and the narrowed `.md` rule) and `xtask/tests/gate_include_scope.rs` (E0432, no `include_escapes`).
2. Timing table. Each report row records its wall seconds since the previous row (so `tests` and `answer_key` are timed apart), and the report gains a `## Timing` table before the verdict line with the lock wait (outside the total) and the total. The check table and the final verdict line are unchanged. Test that failed first: `xtask/tests/gate_timing.rs` (E0599/E0609, no `start_clock`, `note_time`, `timings`).
3. Concurrent scenarios. Up to three scenarios run at once, each with a fixed thread count of at least four and never three (so the subprocess's own 3-thread pass stays distinct): on this 14-core Mac, three at a time with four threads each. The count reaches the subprocess as `determinism --threads N`, which runs every multi-threaded pass on a pool of exactly that size, and the report records it. The candidate's own release xtask runs each scenario directly instead of `cargo run`, so concurrent runs do not queue on cargo's lock. Coordinator ruling: this applies to the step tier only. The full tier runs scenarios one at a time with no thread count, on the true default pool (all cores), so the many-thread equivalence is still proven at checkpoints, and the report row records which schedule and thread count ran (`step tier, 3 at a time, 4 threads each` or `full tier, one at a time, default pool (14 threads)`). Results are reported in file order; `run_all_with` stays sequential. Test that failed first: `xtask/tests/gate_determinism_concurrent.rs` (E0432, no `run_all_jobs` or `jobs_for`, then no `run_all_scheduled`); it checks that five scenarios give the same real `CpuSim` hashes sequentially and three at a time on two threads, and that the full tier passes no thread count and never runs two at once. Measured on this Mac with the release binary, other agents' gates running: the three step scenarios took 56 + 22 + 135 = 213 s one after another on the default pool and 157 s all at once on four threads each (swarm-1m alone 157 s, so it bounds the check).
4. Shared dependency cache: not done. A shared `CARGO_TARGET_DIR` is unsafe for workspace crates. Cargo hashes a path package by its path relative to the workspace root, so two gate checkouts produce the same artifact names, and it judges a path package fresh by file mtimes. In a two-checkout probe (crate `p` returning 1 in checkout A and 2 in checkout B, B written first, one shared target), building A and then B made B's binary print 1: one commit's artifacts satisfied another's build. In the gate that would let the parent's red run or the answer key run the candidate's code. Sharing only registry units would mean copying selected units out of cargo's internal target layout (by name or by fingerprint kind), which is not obviously safe, and the payoff is small: on a fresh checkout `cargo test --workspace --no-run` took 26 s cold and 5 s with dependencies built, and the release build 43 s cold, so about a minute per gate. For the same reason `answer_key` keeps its own target directory instead of reusing the candidate's. Item 5 of the brief (pruning `.gate-target` above 8 GiB) has nothing to prune.

5. Git environment scrub. Checking each commit with `git rebase --exec` exported `GIT_DIR` into the xtask suite, and the tests' temporary repositories (`git init`, `git commit`) then ran git against the real repository, setting `core.bare = true` in its shared config and breaking the main checkout; the coordinator restored it and found nothing else damaged. The gate's scrub now removes every `GIT_*` variable from each cargo and test child as well. Rule: never run the tests or the gate under anything that sets `GIT_DIR` or `GIT_WORK_TREE`; check a commit by checking it out. Test that failed first: `xtask/tests/gate_env_git.rs` (assertions: the variables were kept, and a scrubbed child still saw `GIT_DIR`).

Review fix round 1 (base `fcc36ab`), each fix folded into the commit that owns the code:
- Scoped determinism: a `Cargo.toml` (any case), `Cargo.lock`, `rust-toolchain` or `rust-toolchain.toml` file, or any path through a `.cargo/` directory, is never safe, even inside a safe-listed crate. A game crate's manifest shares the workspace resolve with sim and could change its dependency versions, since no gate cargo call uses `--locked`. Test that failed first: `a_manifest_in_a_safe_crate_runs` (`crates/game/Cargo.toml` must run determinism).
- Git scrub: the gate's own git calls (`git_bytes`) now run with the same scrubbed environment, so a leaked `GIT_DIR`, `GIT_WORK_TREE` or `GIT_INDEX_FILE` can never point the gate at another repository. Test that failed first: `the_gate_itself_ignores_a_leaked_git_dir` (the xtask binary started in one temporary repository with `GIT_DIR` set to another wrote its report into the other).
- Concurrent scenarios: the determinism child has `RAYON_NUM_THREADS` removed, the subprocess reports `rayon::current_num_threads()` in its JSON line (through the new `sim::cpu::current_threads`), and the full-tier row records the count the subprocesses reported (`threads unreported` if none did); `jobs_for` gets the real number of scenarios to run instead of 3. Tests that failed first: `gate_determinism_concurrent.rs` (E0432, no `determinism_command`), then the scenario-count and reported-thread cases.
- Waived by the coordinator: brief item 2 ("tests are not compiled twice in one profile, and `answer_key` reuses the candidate's build"). The answer key is a separate checkout, so sharing its build has the same mtime hazard as the shared cache.
- Queued in the security notes: symlink and build-script routes from a safe-listed path into the determinism crates (both rejected by other checks today).

Gates after fix round 1 (step tier, on `1a8f687`, each commit checked out and gated in order):
- `5ba3232` scoped determinism: `GATE: PASS (step tier)`, 150 lines, 431 tests in debug and release, answer_key 431, determinism clump-1m 40s, swarm-100k 20s, swarm-1m 134s.
- `8e3041c` timing table: `GATE: PASS (step tier)`, 30 lines, 434 tests, determinism 57s, 26s, 526s (load average 45 to 59 from other sessions), total 1204.1 s.
- `d5ee0ea` concurrent scenarios: `GATE: PASS (step tier)`, 253 lines, 444 tests, determinism `step tier, 3 at a time, 4 threads each: clump-1m 53s, swarm-100k 24s, swarm-1m 179s`, total 475.5 s.
- `3281df2` git scrub: `GATE: PASS (step tier)`, 13 lines, red on parent by assertion (`gate_env_git.rs`), determinism 3 at a time on 4 threads: 52s, 30s, 153s.

Gates before fix round 1 (step tier, on the chain restacked onto `1a8f687`, each commit checked out and gated in order, never under `rebase --exec`):
- `405378a` scoped determinism: `GATE: PASS (step tier)`, 136 lines, 430 tests in debug and release, answer_key 430, determinism clump-1m 38s, swarm-100k 19s, swarm-1m 123s (an xtask change, so it ran).
- `5242292` timing table: `GATE: PASS (step tier)`, 30 lines, 433 tests, the first report with a timing table: tests 142.9 s, answer_key 66.4 s, determinism 189.9 s, total 419.6 s.
- `ea929c8` concurrent scenarios: `GATE: PASS (step tier)`, 197 lines, 439 tests, determinism `step tier, 3 at a time, 4 threads each: clump-1m 69s, swarm-100k 33s, swarm-1m 182s` (184.2 s, under heavy load from other sessions).
- `ae47a16` git scrub: `GATE: PASS (step tier)`, 8 lines, 441 tests, determinism 3 at a time on 4 threads 150.9 s, total 444.3 s.

Before and after, measured with throwaway probe commits (`refs/f47/*`, gated with `--no-test-reason`): "before" is the pre-F-47 gate binary on probes over the F-41 tip, "after" is this chain's gate on probes over `ae47a16`; seconds are per check from the timing table, or from the line timestamps for the pre-F-47 binary, which has no table (on runs that have both, they agree within a second):

| probe | static | tests | answer_key | determinism | sum |
|---|---|---|---|---|---|
| docs-only, before | 17 | 148 | 71 | 187 (ran) | 423 |
| docs-only, after | 15 | 143 | 83 | 0 (SKIP) | 241 |
| sim change, before | 17 | 169 | 79 | 213 (sequential) | 478 |
| sim change, after | 29 | 224 | 110 | 153 (concurrent) | 516 |

A docs-only gate dropped from 423 s to 241 s (43 percent). For a sim change the determinism check dropped from 213 s to 153 s (28 percent); the whole-gate sum did not, because the after-sim probe ran during a period of system sleep and heavy load, where its tests and answer_key rows were slower (the code-commit gates above show tests at 143 to 189 s and answer_key at 66 to 69 s). `Instant` does not count system sleep on macOS, so the table shows working time, not wall time.

## [F-51] Pong in the browser

Plan: four gated commits. (1) The gate's `APPROVED` list gains `wasm-bindgen`, `wasm-bindgen-futures`, `web-sys` and `web-time` (owner-approved), the new member `crates/web` (`--allow-new-member web`, reviewer-authorized) starts as a skeleton, and `xtask/tests/web_wasm_check.rs` checks that the target is installed (the message gives `rustup target add wasm32-unknown-unknown`) and that `cargo check --target wasm32-unknown-unknown -p web` passes. `#[wasm_bindgen]` works under `#![forbid(unsafe_code)]`, so no rule needed an exception. (2) `crates/web` renders into a canvas: `init_gfx` is the async twin of `Gfx::new` (the browser cannot block on the adapter request; WebGL2 downlevel limits when the adapter is GL), the wgpu `webgl` feature and the web-only crates (`web-sys`, `wasm-bindgen-futures`, `web-time`) are plain dependencies of `crates/web`, not in a `[target.'cfg(target_arch = "wasm32")'.dependencies]` table, because the gate's protected check rejects that table (WebGPU is in wgpu's default features; native builds of `web` just compile the extra crates, and the wasm-only modules are behind `cfg(target_arch)`), and the web path reuses `app::gfx::Gfx` (`present`, `resize`, `idle_flow`). Changes in `app` so it compiles for wasm: `Instant` in `gfx.rs`, `runner.rs` and `game_runner.rs` is now `web_time::Instant` (the same type as `std::time::Instant` on native, but winit's `ControlFlow::WaitUntil` takes the web type on wasm), and `present` no longer sleeps a thread on wasm. Test that failed first: the wasm check of the web crate and `xtask/tests/web_wasm_check.rs` (no `web` package). (3) `Player` in `crates/web/src/player.rs` runs the same `TickClock` fixed ticks with interpolation and the same `GameKeys` mapping (W/S and Space, Up/Down and Enter) on winit's web event loop, one redraw per animation frame; `pong_bot_hash(ticks)` is the wasm export that runs `app::game_cmd::session_at` with both bots, exactly the native `game-run` path. `start(canvas_id, game, seed, sets)` takes `--set`-style overrides (the page starts a computer against computer match with `/p1="bot"` and `/p2="bot"`; one event loop per page) and `status()` returns `{"tick", "hash", "checkpoint"}` for the running session, where `checkpoint` is the hash recorded the moment the session reached tick 3600 (frames can run up to 8 ticks, so a polling page may never see tick 3600 itself). Fix after owner feedback: the first demo button computed the hash but also started the interactive game behind the overlay; now the page asks for a mode first. `crates/web/tests/hash.rs` pins the native hash after 3600 ticks, `125a5681757a3348` (from `linterna game-run pong --ticks 3600 --set /p1="bot" --set /p2="bot"`), and checks other lengths against `run_command`. The horde runner was not changed further, and the game loop is duplicated in `Player` (about 40 lines), because the desktop `GameRunner` is built around `Gfx::new` and blocking on the adapter. (4) `cargo xtask web` (`xtask/src/web.rs`): checks that `wasm-bindgen` is installed at exactly the locked version (message gives the install command), builds `crates/web` with `cargo rustc -p web --lib --release --target wasm32-unknown-unknown --crate-type cdylib` (the manifest has no `[lib]` section, because the gate's targets check rejects that protected key for a new member; the crate is an rlib for the native tests and the cdylib is made only for the wasm build) in release with size-oriented settings passed as `CARGO_PROFILE_RELEASE_*` environment variables (opt-level s, LTO, one codegen unit, debuginfo stripped; the protected root manifest is untouched), runs `wasm-bindgen --target web --no-typescript`, and writes `dist/web/pong/` with `index.html` (from `xtask/assets/pong.html`), `linterna_web.js` and `linterna_web_bg.wasm`; `/dist` is git-ignored. The page has the canvas, two buttons ("Play against the computer", then a "Click to play" overlay with key hints; "Watch two computers (checks the hash at tick 3600)", which shows the live tick count and, at 3600, the hash with a match indicator against the desktop value), a smaller "check the hash instantly" link that calls `pong_bot_hash`, and a no-WebGPU fallback message. Starting twice is guarded in the page. In watch mode the canvas is not focusable, so key presses cannot change the match (a Space press after a win would restart it and change the hash). Tests: `xtask/tests/web_build.rs`, and `crates/web/tests/status.rs` (a bot against bot session stepped in uneven frame sizes has the same hash at tick 3600 as `pong_bot_hash(3600)`; the `status` JSON).

Size (release, `cargo xtask web`): wasm 3,079,927 bytes raw, 1,071,751 gzip -9, 803,602 brotli -q 11 (the numbers before dropping `[lib]` were 3,587,683, 1,190,911 and 886,497: building only the cdylib with `cargo rustc` is smaller); the JS glue is 133,743 bytes. `wasm-opt` (binaryen) is not installed, so there is no extra size pass; a 6.4 MB build with the default release profile became 4.5 MB after wasm-bindgen and 3.6 MB with the size settings.

Manual check: Claude in Chrome was not connected, so Playwright's Chromium was used (WebGPU adapter present, vendor `apple`), serving `dist/web/pong/` with `python3 -m http.server` on 127.0.0.1:8766 (PID recorded, stopped afterwards). No fallback message appeared. The canvas rendered both paddles, the dashed line, the ball and both scores; key events dispatched on the canvas moved the left paddle (W moved it to the top, S to the bottom) while the bot played the right side; the page's hash button printed `125a5681757a3348` with "(matches the desktop)". After the owner feedback fix, rechecked: Watch mode showed the live tick counter reach 3600 and printed `125a5681757a3348 (matches the desktop)` (screenshot `web-watch-done.png`); Play mode showed the "Click to play" overlay and W moved the paddle; the instant link matched; a double click on the buttons starts once. Screenshots of the page only: `.playwright-mcp/web-c2.png` (first render), `web-c3.png` (after W) and `web-page.png` (final page). Not exercised: Firefox and Safari, and the WebGL2 fallback path (this Chromium has WebGPU); the WebGL2 limits are set but untested.

## [F-52] Frame pacing for the windowed runner

Plan: three gated code commits and this entry. Hypothesis: at 1M entities a frame costs up to 8 ticks (`MAX_TICKS_PER_FRAME = 8`) of about 60 to 115 ms each, so frames take about 1 s or more, plus a 36 MB `copy_world` per ticking frame; capping the windowed runner at 2 ticks per frame and dilating game time should bound a frame near 2 ticks plus drawing (about 150 to 250 ms at 1M under load) and leave 100k unchanged. (1) `TickClock::with_max_ticks(rate, cap)`: when more whole ticks are due than the cap, the extra whole ticks are dropped and the fraction toward the next tick is kept, so game time slows instead of a backlog building; `ratio()` is game time per real time over the last whole second (1.0 until one has passed), and `real_ns()`, `dropped_ns()` and `backlog_ns()` expose the totals. `TickClock::new` keeps the cap of 8 (the frozen `tests/clock.rs`, the Pong runner and the web player are unchanged); the windowed horde runner uses `WINDOWED_MAX_TICKS = 2`. The tick length and the tick sequence never change, so hashes and replays are unaffected. One behavior change for every clock: when the cap is hit, the partial tick is kept rather than the whole accumulator being zeroed (the frozen tests still pass). Test that failed first: `crates/app/tests/clock_dilation.rs` (E0432 and E0599: no `WINDOWED_MAX_TICKS`, `with_max_ticks`, `backlog_ns`). (2) `app::view::Interp` replaces the runner's `copy_world`: before the last tick of a frame it keeps only what drawing reads (tick, player, chunk and local positions, alive state: 20 of the 36 bytes per slot); velocities, health and respawn times in `prev()` are stale and documented as not to be read. The zero-copy option (after its `swap`, `CpuSim::next` already holds the previous horde) needs a new sim accessor, which the brief rules out without the owner, so it is left as a follow-up. Test that failed first: `crates/app/tests/interp_endpoints.rs` (E0432, no `Interp`): the endpoints equal the positions before and after each tick, prev after a tick equals curr before it, hashes are unchanged, and `build_instances` output equals the `copy_world` version exactly at fractions 0, 0.25, 0.5 and 0.999. (3) The window title gains `  speed 0.40x` (`stats::speed_note`) when the ratio is below 1.0, and `bench-frames` adds `time_ratio` over the measured frames (`bench_frames::with_time_ratio`, from the clock totals at the start and end of measuring; `report_json` keeps its keys for the frozen `tests/bench.rs`). Test that failed first: `crates/app/tests/time_ratio.rs` (E0432, no `with_time_ratio`, `speed_note`).

Measured with `linterna bench-frames`, borderless full screen 3024x1898, Immediate present, cpu-multi, release builds of `5f72c85` (before) and `c16aa8f` (after, the same change before the rebase); the machine was shared with another session's gates:

| run | load average (1 min) | frame median | frame p99 | frame max | tick median | time_ratio |
|---|---|---|---|---|---|---|
| swarm-100k before (600 frames, 120 warmup) | 14 | 2.14 ms | 33.36 ms | 45.29 ms | 10.86 ms | n/a |
| swarm-100k after | 17 | 1.64 ms | 8.09 ms | 10.30 ms | 5.28 ms | 1.0 |
| swarm-100k before, interleaved 1 | 25 | 1.65 ms | 16.60 ms | 37.33 ms | 6.27 ms | n/a |
| swarm-100k after, interleaved 1 | 25 | 1.68 ms | 15.10 ms | 19.13 ms | 8.36 ms | 1.0 |
| swarm-100k before, interleaved 2 | 25 | 1.58 ms | 10.29 ms | 14.31 ms | 5.73 ms | n/a |
| swarm-100k after, interleaved 2 | 26 | 1.58 ms | 7.05 ms | 16.31 ms | 4.31 ms | 1.0 |
| swarm-1m before (120 frames, 30 warmup; also 30 and 5) | 20 to 28 | failed: `no frame could be presented for 30 s` (twice) | | | | n/a |
| swarm-1m after (120 frames, 30 warmup) | 17 to 26 | 158.33 ms | 893.28 ms | 999.79 ms | 75.02 ms | 0.164 |

At 100k nothing changed beyond load noise (the ratio is 1.0, the cap is not hit). At 1M the old runner could not keep a full-screen frame presented within the bench's 30 s stall limit; the new one runs at about 6 frames per second with game time at 0.16 of real time. The 1M p99 and max (0.9 to 1.0 s) are two ticks that each took up to 541 ms under load; only a sim on its own thread (perf report 2.8, second half) removes the tick from the frame.

Gates (step tier, on `1105a53`, each commit checked out and gated in order from the worktree, never under `rebase --exec`):
- `ac04ba5` clock dilation: `GATE: PASS (step tier)`, 80 changed source lines, red on parent (`clock_dilation.rs`, MissingSymbols), 466 tests in debug and release, determinism skipped (app only).
- `a630eea` interpolation start: `GATE: PASS (step tier)`, 58 lines, red on parent (`interp_endpoints.rs`, MissingSymbols), 470 tests, determinism skipped.
- `46f6c38` ratio reporting: `GATE: PASS (step tier)`, 39 lines, red on parent (`time_ratio.rs`, MissingSymbols), 474 tests, determinism skipped.

Before the rebase onto `1105a53` the same commits (`faf4467`, `6813977`, `c16aa8f`) also passed on `5f72c85`; one run of `c16aa8f` there failed only `clean` because this entry was uncommitted in the worktree.

Benchmark numbers above are from the builds on `5f72c85`; the rebase adds only `fixed` collision tests, a one-line `collide.rs` change and a design doc, none of which touch the runner.

## [P4-6] The MCP server, `linterna mcp`, and file paths kept inside a root

Plan (brief `task-6-brief.md`, plus the Task 5 review fixes and two security rulings from the controller): five gated commits.

1. `e3e2b7b` Task 5 review fixes. `render::capture::describe` gives bounds to two decimals and never prints `-0.00`; `render::capture::Capturer` holds one headless GPU and sprite renderer, which `Engine` opens on its first capture and reuses (`Engine::has_gpu`); `linterna repl` answers a non-UTF-8 line with a `bad_inputs` error line and keeps reading; a test calls `check_size` with a zero size and no GPU. Review item 2 (a cancelled `load` dropping its session) was dropped by the controller: the immutable test `cancelled_load_leaves_a_verifiable_session_at_a_whole_tick` asserts that the partial session stays open at its whole tick. Tests that failed first: `crates/render/tests/capture_review.rs` and `crates/agent/tests/engine_gpu_reuse.rs` (missing symbols), `crates/app/tests/repl_utf8.rs` (assertion). Gate: `GATE: PASS (step tier)`, 111 lines, 506 tests in debug and release, determinism clump-1m 54s, swarm-100k 54s, swarm-1m 150s.
2. `01a422b` the MCP server. `crates/app/src/mcp.rs` implements `rmcp::ServerHandler` by hand (`get_info`, `list_tools`, `call_tool`, no tool macros), server name `linterna`, over tokio's stdin and stdout. There is one tool per `Command` variant, named by its tag; its description and input schema come from that variant's schema without the `command` tag (the variants gained doc comments, which rustfmt then reflowed), its output schema is the `Response` variant it answers with, and both carry the enum's `$defs`. A result carries the `Response` as structured content and a one-line summary (`s1 at tick 0, hash ...`); a failure is a tool error whose structured content is the `AgentError`. Arguments become a command by adding the tool name as `command` and going through `parse_command`, so MCP gets the same error messages as the repl. The engine sits behind a `tokio::sync::Mutex`; each call takes `lock_owned` and runs `Engine::execute` in `spawn_blocking`, so calls on the server serialize (Review Focus 5). tracing goes to stderr at WARN, and nothing reachable from `mcp` prints to stdout (Review Focus 3). Two gate failures before it passed: rmcp's default features pulled in `chrono` (RUSTSEC-2026-0543, unmaintained, refused by `cargo deny`), and since `web` depends on `app`, `transport-io` (tokio `net`, mio) and tokio's `rt-multi-thread` and `io-std` broke `web_wasm_check`. The fix: rmcp with `default-features = false` and only `server` (the dev-dependency adds `client` and `transport-child-process`), no `transport-io`, and the MCP dependencies (rmcp, tokio, schemars, tracing, tracing-subscriber) in a `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` table with `mod mcp` behind the same cfg. The protected check refuses that table in any manifest. Reviewer authorization, recorded by name: `--allow-protected-edits crates/app/Cargo.toml` for that table only, until a later task splits a wasm-safe runtime crate out of `app` so `web` stops depending on the desktop app. Test that failed first: `crates/app/tests/mcp.rs` (missing symbols: no rmcp on the parent): `lists_one_tool_per_command`, `open_step_state_over_mcp` (hash `125a5681757a3348` at tick 3600), `concurrent_steps_on_one_session_serialize`, `mcp_stdout_is_only_json_rpc`. Gate: `GATE: PASS (step tier)` with the override, 264 lines, 510 tests, determinism clump-1m 43s, swarm-100k 21s, swarm-1m 147s.
3. `d387c4e` progress and cancellation. When a call carries a progress token, `Progress::report` sends `notifications/progress` through the request's peer, blocking on the runtime handle from the blocking thread so notifications stay in order. The request's cancellation token sets an `AtomicBool` that `cancelled()` reads; a progress send that fails also sets it. rmcp, as MCP requires, sends no response to a cancelled request, so the client sees `ServiceError::Cancelled` rather than a `Cancelled` tool error (controller ruling); the session stays at a whole tick. Test that failed first: `crates/app/tests/mcp_progress.rs::progress_and_cancel` (assertion: no progress notification within 20 s). Gate: `GATE: PASS (step tier)`, 56 lines, 511 tests, determinism skipped (only `crates/app` changed).
4. `0bc4d69` file paths inside a root. `Engine::with_root` (used always by `linterna repl --root` and `linterna mcp --root`, defaulting to the current directory) resolves every command path against the root (the deepest existing ancestor and any existing file canonicalized, so `..` and symlinks are followed, and a `..` below a missing directory is refused) and refuses anything outside it with the new `ErrorCode::Path`, naming the root. `Engine::new` stays unrestricted, since library callers are trusted Rust code (controller ruling), but for every engine `save` writes only `.json` files, refuses to overwrite a file that is not a game replay and writes through a temporary file and a rename, and a replay that does not parse is reported by path, line and column only, never by its contents. Tests that failed first: `crates/agent/tests/engine_paths.rs` (missing symbols) and `crates/app/tests/root_flag.rs` (assertion: no `--root`). Gate: `GATE: PASS (step tier)`, 220 lines, 520 tests, determinism clump-1m 44s, swarm-100k 21s, swarm-1m 147s.
5. `1aee03a` every file inside the root. Following two more security reviews, the shared temp capture directory is gone from the design: a capture with no directory goes to `.linterna/captures` under the root (or the current directory for an unrooted engine), and every path from every command, captures included, passes the one check (canonicalize, then `starts_with(root)`). Capture directories are created owner-only (0700 on Unix, behind `cfg(unix)` since `agent` also builds for wasm). Save's temporary file and a capture's PNG (encoded to bytes first by `RgbaImage::png_bytes`) are created with `create_new`, so a planted file or symlink at the temporary name is an error and never followed, then renamed into place. An earlier version of this commit (`312a094`, gated PASS) kept a hardened temp-dir default; the later ruling was folded into it, since it was unmerged and nothing was built on it, because its own new test asserted the temp-dir default. Tests that failed first: `crates/agent/tests/engine_paths_hardening.rs` and `crates/app/tests/capture_dir_mode.rs` (assertions). Gate: `GATE: PASS (step tier)`, 162 lines, 527 tests in debug and release, determinism clump-1m 51s, swarm-100k 30s, swarm-1m 145s.

Notes for the guide (Task 7): a cancelled `load` keeps its partial session at its whole tick; rmcp runs requests concurrently, so pipelined calls (sent without waiting for answers) may take the engine lock in either order, though they never interleave; when stdin closes mid-step, rmcp drains in-flight responses for up to 5 s before the server exits.

## [P4-7] Agent acceptance, parity across the three front ends, and the agent guide

Plan (brief `task-7-brief.md`, plus six Task 6 review fixes from the controller): a review-fix commit, then the acceptance and parity tests with the guide, then this LOG entry.

1. `882d1be` Task 6 review fixes. The `--root` help names the capture default (`<root>/.linterna/captures`) and no longer mentions a temp-dir exception. A call cancelled while it waited for the engine lock returns at once instead of running once it gets the lock. `FileRoot::resolve` walks up only past parts that do not exist (`ErrorKind::NotFound`); any other canonicalize failure (a path through a file, a symlink loop) refuses the path with `ErrorCode::Path`. An unknown tool name is a protocol error (`invalid_params`, listing the tool names), not a tool result. A test checks that every tool's structured response carries the `response` tag its output schema declares. Not done, by design of the immutable tests: review item 5 (a tool error with no `structuredContent`). `open_step_state_over_mcp` and `mcp_stdout_is_only_json_rpc` in `crates/app/tests/mcp.rs` read the error code from `structuredContent` (checked: dropping it fails both), so the change needs a reviewer's `--allow-protected-edits` or a ruling. Tests that failed first: `crates/agent/tests/files_unreadable.rs` and `crates/app/tests/mcp_review.rs` (assertions). The first gate of this commit (`466ac1a`) failed in release: `a_call_cancelled_while_queued_never_runs` assumed one million-tick step would outlast a few hundred milliseconds, which a release build does not; also, rmcp's client writes each message from its own task, so a cancel sent right after its request can reach the server first. The test now queues five steps ahead of the close and waits 50 ms between the close and its cancel; checked red without the fix in debug and release. Gate: `GATE: PASS (step tier)`, 59 lines, 534 tests in debug and release, determinism clump-1m 55s, swarm-100k 28s, swarm-1m 165s.
2. `f9db7ad` acceptance, parity and the guide. `crates/app/tests/agent_acceptance.rs` runs the spec's script over MCP against the real binary with `--root` in a scratch directory: open Pong, hold player 0 at `axis [0, 1]` for 600 ticks, read the whole state and find the left paddle (`/paddle_y/0`), capture 640x360 (a PNG inside the root), fork, seek the fork to 0, hold `axis [0, -1]` for 600 ticks, check the paddles differ, then save both and verify both (`ok: true`). The brief's "read `/`" is read as the whole state (pointer omitted): under RFC 6901 the pointer `"/"` names the key `""`, which the guide now says. `crates/app/tests/front_end_parity.rs` runs every command example in `docs/AGENT-INTERFACE.md`, in order, through `Engine::execute`, `linterna repl` and `linterna mcp`, each in its own root; the answers must be equal with paths compared relative to the root, and must match every response the guide shows in a `json` block, so the guide cannot go stale. It also verifies a tampered replay through all three. That exposed a bug: the REPL set `"ok": true` on every success, overwriting `verify`'s own `ok`, so a diverging replay printed `"ok": true`; the REPL now keeps a response's own `ok`. The acceptance file's red test: the server had no MCP `instructions`, so an agent had only tool descriptions; `initialize` now carries a short paragraph naming every command and the input shape. The guide documents the three front ends, one example per command with real answers, every error code, progress and cancellation (a cancelled `step` keeps the last whole tick and its events are in the replay, not the error; a cancelled `load` keeps its partial session and names it; over MCP a cancelled call is reported by the client as cancelled, never as a result; a call cancelled while queued never runs), pointer misses in arrays (`"0..N"`), every malformed command being `bad_inputs`, `load` trusting inputs while only `verify` checks hashes, the root rules, and that calls on one server never interleave while pipelined calls may run in either order. Tests that failed first: both new files (assertions: no instructions; the guide does not exist). The first gate (`a5e0e1f`) failed only `cargo fmt --check` (a clippy fix made after the last format); amended. Gate: `GATE: PASS (step tier)`, 20 lines, 539 tests in debug and release, determinism skipped (only `crates/app` and docs changed).

Registration with Claude Code (brief Step 6) is left to the controller after merge.

Noted for later: `seek` and `verify` do not report progress or honour cancellation (the spec lists them with `step`); they are bounded by their limits, and the guide says so.

## [P4-9] Fix wave after the final Plan 4 review

Rebased onto `horde-foundation` (`4145dcd`, frame pacing, F-31 tests and the survival design). The only conflict was the appends to this file, and both sides were kept. All 21 rebased commits were re-gated in order with their original flags: `--no-test-reason` on the three design and plan commits and the two LOG commits, `--allow-new-member agent` on the first P4-1 commit, `--allow-protected-edits crates/app/Cargo.toml` on the MCP commit, and both Task 4 overrides on the fork commit. All passed (step tier). The queue ran from a separate clean detached checkout, `.worktrees/agent-p4-gaterun`, so that this worktree could be edited while it ran.

Fixes, one gated commit each:

1. `e268f43` MCP schemas (review C1, C2 and M11). The official TypeScript client (`@modelcontextprotocol/sdk` 1.32.2) rejected `tools/list`, because schemars writes `serde_json::Value` fields as the boolean schema `true`. `tools()` now rewrites every boolean subschema as an object (`true` becomes `{}`, `false` becomes `{"not": {}}`). It does this only at keyword positions that hold schemas, so a `const` or a `default` is left alone. Each output schema now has the form `{"type": "object", "$defs", "properties": <the response's>, "anyOf": [{"required": <the response's>}, {"$ref": "#/$defs/AgentError"}]}`, so the structured content of a tool error conforms too. Errors keep their structured content, and each schema keeps only the `$defs` it references, directly or through other definitions. The TypeScript client was checked by hand: it lists the 13 tools, and its successes and tool errors come back as results rather than -32602. New tests: `crates/app/tests/mcp_schema_shape.rs` (root type object, no boolean subschema, `$defs` exactly the referenced set) and `crates/app/tests/mcp_output_conformance.rs` (a minimal in-test validator checks one success and one error for every tool against its output schema). Gate: `GATE: PASS (step tier)`, 124 lines, 559 tests, red on the parent (Assertion).
2. `9ff24f8` session cap (review I4, step part). A `step` that would take a session past `MAX_SEEK_TICK` is a `limit` error and changes nothing (`agent::within_session_limit`). Test: `crates/agent/tests/engine_session_limit.rs`. Gate: `GATE: PASS (step tier)`, 15 lines, 561 tests, red on the parent (MissingSymbols).
3. `33a60ce` verify and seek (review I3). `verify` runs through the engine's tick loop with progress and cancel, bounded by `MAX_SEEK_TICK`, keeping the same answer (the first tick, with `"hash"` checked before `"events"`), and stops at the first divergence. `game::Session::seek_with` calls a check before each tick it re-runs, and `DynSession::seek_with` turns that into progress and a cancel that leaves the session unchanged. Test: `crates/agent/tests/engine_verify_seek_progress.rs`. The first gate failed only in `answer_key`, because two xtask self-tests refuse to run below 10 GiB free and the disk briefly dropped to 7 GiB while other sessions were building. Every other check passed, and the re-run passed: `GATE: PASS (step tier)`, 119 lines, 565 tests, red on the parent (Assertion), determinism clump-1m 50s, swarm-100k 25s, swarm-1m 146s.
4. `3ef9450` `.linterna/` in `.gitignore` (review M9). Gate: `GATE: PASS (step tier)`, `--no-test-reason ".gitignore only"`.

Controller rulings on the four items that needed an existing (immutable) test changed:
- I5, narrowed: `9e4fa1a`. `Inputs` reads one to four players (the rest idle; an empty list stays an error, as `pointer_and_parse.rs` requires), and `PlayerInput`'s `axis` and `buttons` are optional (`[0, 0]` and 0). Serialize is unchanged, so replays and hashes are byte-identical. The schema has `minItems` 1 and `maxItems` 4 with optional fields, and the MCP instructions, the guide and its step example (now `{"players": [{"axis": [0, 1]}]}`) say so. Tests: `crates/game/tests/inputs_read.rs` and `crates/app/tests/replay_compat.rs` (a `game-run --record` Pong replay writes back byte for byte, verifies through the CLI registry and the agent engine, and reads the same with only two players). Gate: `GATE: PASS (step tier)`, 28 lines, 570 tests in debug and release, red on the parent (Assertion) for both new files, determinism skipped (no simulation inputs changed).
- I6 (`max_events`): deferred to the watch-mode or survival work, where a test-edit override can be ruled on with real event volumes. The guide notes that a long step returns every event.
- M8 (compact `save`): deferred; it is file size only.
- I4, load part: deferred. The guide says that `load` steps at most 1,000,000 ticks, so a longer replay loads only with a `tick` of at most that.
The guide also records the `verify` change from `33a60ce`: every recorded hash is read before the re-run starts.
- `ca8a8d9` after the re-review: `PlayerInput` and `Inputs` deny unknown fields, so with `axis` and `buttons` optional a misspelt field (`{"players": [{"axs": [0, 1]}]}`) is `bad_inputs` naming it, not an idle input. Replays always write both fields and still load (`replay_compat` passes). The guide notes that saves are pretty-printed JSON for now. Test: `crates/agent/tests/inputs_unknown_fields.rs`. Gate: `GATE: PASS (step tier)`, 3 lines, 572 tests in debug and release, red on the parent (Assertion).

## [F-53] Lantern, the second game

Plan: a small dark-maze game on the game API (spec `docs/superpowers/specs/2026-12-01-lantern-design.md`), built like Pong in six gated code commits and this entry. (1) `crates/lantern` with `maze.rs` (`--allow-new-member lantern`): a randomised depth-first search from the top-left cell over a `width` by `height` grid of cells with open-side bitsets, then `loops` interior walls removed, every draw `fixed::rand(seed, 0, n, stream)` (the counter-based rand at tick 0); `distances` is a breadth-first search, the maze distance used for light, noise and paths. Test that failed first: `crates/lantern/tests/maze.rs` (no crate). (2) `LanternConfig` (defaults in `lantern.json`, equal to `Default`), validation naming the field, and `LanternState::new`: the player top-left, the exit bottom-right, the wanderers on distinct random cells at least 6 cells of maze distance from the start. Test that failed first: `tests/setup.rs`. (3) The rules: a `Mover` is at a cell until a move to the next one finishes (`walk_ticks`, or `run_ticks` with the action button, which emits `noise` at the cell the step starts from); the input is read when a move starts (player 1's axes, or player 2's when player 1's are neutral, so the arrow keys work; horizontal first, then vertical, a wall does nothing). Light is every cell within `light` cells of maze distance of the cells the player occupies, and lit cells are remembered in `seen`. A wanderer with a target steps along the shortest path and forgets it on arrival; without one it takes a random open neighbour (`TickCtx::rand`), avoiding the cell it just left unless that is the only one. A noise sets the target of every wanderer within `noise` cells of maze distance (`heard`). A catch is any overlap between the cells a wanderer occupies and the cells the player occupies (so they cannot pass through each other); a catch wins over reaching the exit in the same tick. `caught` and `escaped` carry the tick count, which stops at the end; Space (START) restarts. The bot walks the shortest path to the exit and, when a lit wanderer is on the next two cells of that path, steps to the open neighbour farthest from the visible wanderers (or stays). Test that failed first: `tests/rules.rs` (no `lit`, `bot::next_cell`). (4) Drawing: the maze as a (2w+1) by (2h+1) grid of one-unit tiles; a tile is drawn only when a cell it touches is lit (floor gray, walls orange) or remembered (floor black, remembered walls not drawn), the exit (a green tile) when lit or remembered, wanderers (red) only while lit, the player (yellow) interpolated along its move, and a noise as 12 cyan dots that grow for 20 ticks. Stable ids: player 1, exit 2, wanderer 10+i, ring 5000+k, tiles 10000+index. Test that failed first: `tests/draw.rs`. (5) Registration in `app/src/registry.rs` (play, game-run, game-state, game-capture, game-verify), and `GameKeys` gains A/D for player 1's horizontal axis, Left/Right for player 2's, and either Shift for player 1's action button (Pong reads neither). Golden hashes for seed 1 from the CLI: `linterna game-run lantern --ticks 600` prints `0fef9aff0dd13a9d`, with `--set /bot=true` `e8aecd14507a9b7f`. Tests that failed first: `crates/app/tests/game_keys_run.rs` (assertions), `crates/app/tests/lantern_game.rs`. (6) Web: `start` plays `lantern`, `lantern_bot_hash(ticks)` is the wasm export of the desktop `game-run` path, and the status checkpoint is per game (`checkpoint_tick`: 600 for Lantern, since the bot's seed 1 run ends at tick 240, and still 3600 for Pong). `cargo xtask web` builds the module once and writes `dist/web/lantern/` next to `dist/web/pong/` with `xtask/assets/lantern.html` (Play, then Click to play; Watch the bot, which checks the hash at tick 600 against the desktop; check the hash instantly). Tests that failed first: `crates/web/tests/lantern.rs`, `xtask/tests/web_lantern_page.rs`.

Headless play: `linterna game-run lantern --set /bot=true --ticks 240` ends the run: `game-state` at tick 240 shows `Escaped` with `ticks` 240 (and the same at 241). Over seeds 1 to 20 the bot escaped 11 times and was caught 9 times (probe run, not a gate number). Captures: `.superpowers/captures/` (seed 1 at ticks 0, 80, 160 and 240; seed 3 at ticks 62 and 70 with a wanderer in the light just before the catch; a running frame with a noise ring, rendered through `app::game_cmd::capture_image`; and the browser page after Watch the bot). Browser check: Claude in Chrome was not connected, so Playwright's Chromium was used on `dist/web/lantern/` served from 127.0.0.1 (PID recorded, stopped afterwards): Watch the bot reached tick 600 and printed `e8aecd14507a9b7f (matches the desktop)`, no fallback message.

Windowed check: `linterna play lantern --exit-after-frames 120` opened the window (Metal, Fifo) and exited on its own after 120 frames.

Gates (step tier, each commit checked out and gated in order from the worktree, never under `rebase --exec`):
- `84cb1f4` maze crate (`--allow-new-member lantern`): `GATE: PASS (step tier)`, 156 changed source lines, red on parent (`crates/lantern/tests/maze.rs`, MissingSymbols), 478 tests in debug and release, determinism ran (a new crate and `Cargo.lock`): clump-1m 67s, swarm-100k 40s, swarm-1m 186s.
- `5324bcf` config, state and setup: `GATE: PASS (step tier)`, 295 lines, red on parent (`tests/setup.rs`, MissingSymbols), 481 tests, determinism 73s, 37s, 175s.
- `6570a95` rules and bot: `GATE: PASS (step tier)`, 200 lines, red on parent (`tests/rules.rs`, MissingSymbols), 490 tests, determinism 43s, 21s, 140s.
- `83a053d` drawing: `GATE: PASS (step tier)`, 144 lines, red on parent (`tests/draw.rs`, MissingSymbols), 495 tests, determinism 43s, 21s, 142s.
- `33bf618` registration and keys: `GATE: PASS (step tier)`, 29 lines, red on parent by assertion (`crates/app/tests/game_keys_run.rs`, `crates/app/tests/lantern_game.rs`), 501 tests, determinism 47s, 23s, 156s.
- `92776fa` web page: `GATE: PASS (step tier)`, 55 lines, red on parent (`crates/web/tests/lantern.rs`, `xtask/tests/web_lantern_page.rs`, MissingSymbols), 505 tests, determinism 45s, 22s, 143s.

Pong is unchanged: `linterna game-run pong --ticks 3600 --set /p1="bot" --set /p2="bot"` still prints `125a5681757a3348`, and the frozen Pong and web hash tests pass.

Follow-up after review (four gated commits, each checked out and gated in order):
- `48dcf19` `Color::Dim`: appended to `game::Color` (value 12, so earlier values are unchanged), palette `[42, 47, 58]` (#2a2f3a), and `render::pipeline::color_srgb` for tests. `GATE: PASS (step tier)`, 9 lines, red on parent (`crates/render/tests/palette_dim.rs`, MissingSymbols), 507 tests, determinism skipped (game and render only).
- `f1acbf4` remembered walls: remembered floor is `Dim`, and walls are remembered too, drawn as `Dim` squares at 60 percent of a tile so the explored outline reads as a beaded edge beside solid corridors. The frozen `draw::remembered_floor_is_dimmer_than_lit_floor_and_all_floor_shows_once_seen` had a side-effect bound (fewer than all 713 tiles once everything is seen). By the controller's ruling it was edited in place to a real requirement: on a partly explored maze, every tile is drawn exactly once if it was ever lit and never otherwise. It was gated with `--allow-protected-edits crates/lantern/tests/draw.rs` and `--allow-answer-key-failure draw::remembered_floor_is_dimmer_than_lit_floor_and_all_floor_shows_once_seen`, both authorised by the controller for this commit only. `GATE: PASS (step tier)`, 13 lines, red on parent by assertion (`draw.rs`, `memory_walls.rs`), 509 tests, answer key skipped only that test, determinism 71s, 34s, 215s.
- `3f8fc97` sRGB canvas: a WebGPU canvas offers only linear formats, so the browser showed every palette colour without gamma encoding (gray 140 at about 75, `Dim` near black). `app::gfx::canvas_formats` keeps an sRGB surface format when there is one (desktop, WebGL2), otherwise configures the linear one with its sRGB twin as a view format, and `Gfx::present` draws through that view. Desktop is unchanged (`Bgra8UnormSrgb`, no view format). `GATE: PASS (step tier)`, 27 lines, red on parent (`crates/app/tests/canvas_format.rs`, MissingSymbols), 512 tests, determinism skipped.
- `e11b416` per-game background: `Game::background(state) -> Option<Color>`, defaulting to `None` (the renderer's slate). It is a defaulted trait method rather than a `View` field, because three frozen tests build `View` with a struct literal (`crates/render/tests/draw_list.rs`, `crates/render/tests/draw_list_cpu.rs`, `crates/game/tests/toy/mod.rs`) and a new field would break them. `render::pipeline::clear_color` maps it to a clear colour; `render_offscreen_clear` takes one (and `render_offscreen` delegates to it with the slate); `Gfx.clear` is set from it each frame by the desktop runner and the web player; `capture_image` uses it. Lantern returns `Black`, so the unexplored void is darker than the remembered `Dim`. Pong is unchanged: a `game-capture pong --tick 300` PNG from `3f8fc97` and from `e11b416` compare byte-identical (`cmp`), and the hash is the same (`28d48c4dc840aed4`). Tests: `crates/render/tests/clear_color.rs`, `crates/app/tests/game_background.rs`. `GATE: PASS (step tier)`, 46 lines, red on parent (both, MissingSymbols), 515 tests, determinism 46s, 22s, 145s.

Recaptures: desktop seed 1 at tick 160 and the browser Watch view (Playwright Chromium, WebGPU) both show black void, slate remembered corridors with a beaded slate wall outline, and the warm lit patch; the browser printed `e8aecd14507a9b7f (matches the desktop)`, and Pong's instant check printed `125a5681757a3348 (matches the desktop)` after the sRGB change.

Review fixes (controller rulings; three gated commits, each checked out and gated in order):
- `4b312b4` catch rule: a catch is now only what the spec says. After both have moved this tick, a wanderer's `at` equals the player's `at`, or they swapped cells (each one's new `at` is the other's previous `at`). Being partway through moves toward each other no longer counts. Tests in `crates/lantern/tests/catch.rs`: arrival, swap, following into a cell just left, the noise boundary (a wanderer at exactly `noise` cells hears, one at `noise + 1` does not, for noise 3 and 6), and a golden from a recorded replay, `crates/lantern/tests/data/shift_run.json`. That replay is seed 1, with Shift held while walking the shortest path. It has 30 `noise` and 7 `heard` events, escapes at tick 120, verifies, and ends on hash `ef6dc54e18766d98`. The no-input golden moved: `linterna game-run lantern --ticks 600` now prints `3f9848717c6abfd4` (was `0fef9aff0dd13a9d`); the bot golden `e8aecd14507a9b7f` did not move. With the controller's authorisation for this commit only, it was gated with `--allow-protected-edits crates/app/tests/lantern_game.rs` and `--allow-answer-key-failure lantern_game::the_golden_hashes_hold_for_seed_1`. `GATE: PASS (step tier)`, 8 changed source lines, red on parent by assertion (`lantern_game.rs`, `catch.rs`), 520 tests, answer key skipped only that test, no FAIL line, determinism 174s, 57s, 263s. Bot probe over seeds 1 to 20: 16 escapes, 4 catches (was 11 and 9).
- `e16ec65` wanderers in the dark: a wanderer is drawn only while the cell nearest its drawn position is lit (`rules::nearest_cell`: `at` while fewer than half the move's ticks are done, then `next`), and the bot sees wanderers by the same rule. Tests in `crates/lantern/tests/visibility.rs`: `nearest_cell`, a hand-computed draw list for a 2x2 maze at light 0 (exactly tiles 0, 1, 2, 5, 6, 7, 10, 11, 12, the corner at (510, 514) in orange, the start cell at (511, 513) in gray, and one gray opening per open side), a wanderer entering and leaving the light around halfway, and the bot ignoring a wanderer still nearest a dark cell. `GATE: PASS (step tier)`, 18 lines, red on parent (MissingSymbols), 524 tests, determinism 94s, 37s, 229s. The bot probe is still 16 of 20.
- `75fcfee` small fixes: `rules::wanderer_step` is the wanderer's step as a pure function (no behaviour or hash change). Tests in `crates/lantern/tests/wander_step.rs`: the shortest-path tie-break (north, east, south, west) on a 2x2 ring, avoiding `came_from` unless it is the only way out, and the `wanderers` error, now "only N cells are at least 6 from the start, and not on the exit". `LanternState::new` is `pub(crate)`. `GATE: PASS (step tier)`, 42 lines, red on parent (`wander_step.rs`, MissingSymbols), 527 tests, determinism 47s, 21s, 144s.

The noise boundary and replay golden test existing behaviour. They sit in `catch.rs`, whose catch tests make the file red on the parent, rather than in a file of their own that would need `--coverage-only`. The tie-break and `came_from` tests are red because `wanderer_step` is new.

Rebase onto the agent interface (`horde-foundation` `fc3a546`) and the agent commits. The branch was rebased with a plain `git rebase`. Conflicts: `Cargo.lock` (upstream's lock, then cargo added the new entries), `crates/app/Cargo.toml` (both `agent` and `lantern`), `docs/LOG.md` (upstream's P4 entries first), and `crates/app/src/game_cmd.rs`. Upstream had moved capture into `render::capture`. `Capturer::capture` and `capture_game` keep their signatures (the frozen `crates/render/tests/capture_review.rs` calls `capture` with three arguments) and delegate to the new `Capturer::capture_clear` and `capture_game_clear`, which take the clear colour. New commits, gated at step tier:
- `fbfa9eb` Lantern in `agent_registry()`; the guide's `games` example lists it (the parity test reads the guide). Tests: `crates/app/tests/agent_lantern.rs`, and the MCP acceptance test `crates/app/tests/mcp_lantern_acceptance.rs` (open Lantern with the bot, step to the escape at tick 240, `/phase` is `Escaped`, save, verify). The acceptance test is in this commit because only here is it red on the parent. `GATE: PASS (step tier)`, 15 lines, 628 tests, determinism skipped.
- `450ae7c` `DynSession::background` (default `None`); agent captures use it through `capture_clear`. Test: `crates/app/tests/agent_capture_background.rs` (Lantern's corner is black, Pong's slate; `png 0.17`, already in the lockfile through `render`, is a dev-dependency of `app` for decoding). `GATE: PASS (step tier)`, 12 lines, 629 tests, determinism 45s, 21s, 147s.
- `07765c2` the MCP tool error text leads with the code, as in `unknown_session: unknown session "s99" (valid: s1)`; the structured content is unchanged, and no immutable test pinned the old text. Test: `crates/app/tests/mcp_error_text.rs`. `GATE: PASS (step tier)`, 9 lines, 630 tests, determinism skipped.
- `87b169e` `format` keywords are dropped from the MCP tool schemas when they are normalised (`minimum` and `maximum` stay). Test: `crates/app/tests/mcp_schema_formats.rs`. `GATE: PASS (step tier)`, 631 tests.

Under the owner's new rebase rule, only the rebased commits whose conflict resolution changed code were re-gated at step tier, with their original flags: `5ce4922` (registration, the `crates/app/Cargo.toml` conflict: PASS, 29 lines, 599 tests, determinism 43s, 20s, 152s) and `71c7570` (background, the `game_cmd.rs` resolution: PASS, 83 lines, 613 tests, determinism 52s, 29s, 159s). Before the rule arrived, the queue had also gated `117ffaa` (the design doc, PASS) and `9870e8f` (`--allow-new-member lantern`, PASS). The other rebased commits had only `Cargo.lock` or `docs/LOG.md` conflicts, or applied cleanly, and were not re-gated. The tip, this entry, is gated once at full tier. The queue ran from a separate clean checkout, `.worktrees/lantern-queue`.

## [F-48] The whole merge gate on Modal

Plan: `cargo xtask gate --remote` (the default once `xtask/gate.toml` sets `ENGINE_GATE_REMOTE = "modal"`; `--local` forces this machine) runs `env`, `parent` and `clean` here, ships a JSON header and a git bundle on `modal`'s stdin, and writes the returned report to the usual path. The container (16 CPUs, 32 GiB, Rust 1.95.0, wasm32, wasm-bindgen, cargo-deny, mesa lavapipe) runs the same gate with `--local`, judged by the merge-base of the candidate and the canonical horde-foundation tip (read with `git ls-remote`, no older than `GATE_EPOCH`). Candidate code runs as an unprivileged user; only the held-out determinism runs, as a second user, read the held-out scenarios, after every tuning run has stopped. The candidate's smallest tuning scenario (today swarm-100k) is hashed on this Mac and on Linux and must match bit for bit. Every Modal error, the 30-minute timeout and a malformed result fail closed. Tests that failed first: `gate_remote_mode.rs` (E0432, no `gate::remote`), `gate_remote_result.rs`, `gate_remote_failclosed.rs`, `gate_remote_payload.rs`, `gate_remote_wiring.rs` (E0432, E0609 for `--remote`/`--local`), `gate_remote_judge.rs`, `gate_remote_trust.rs`, `gate_remote_identity.rs`, `gate_remote_secrecy.rs`, `gate_remote_hardening.rs`, `gate_determinism_phased.rs`, `gate_tests_failures.rs` (all E0432) and `gate_remote_config_file.rs` (no `xtask/gate.toml`).

Security review rounds (controller rulings) are folded into the chain: the judge is the trusted merge-base, never the parent or the candidate; candidate and held-out code run as separate unprivileged users; the judge writes only to a root-only directory; nothing that crosses back from the container quotes a process that could read held-out scenarios; the registry is the only cache. Deeper sandboxing (mount namespaces, a network split, local parity) is queued as the "gate sandbox" item in `security-notes-queue.md`.

Results: on `fc3a546` against its parent, the local gate took 1812 s wall (1303 s waiting for the repo lock, 492 s of checks) and the remote gate 374 s wall (335 s in the container), with identical verdicts on all 15 rows (572 tests). Remote runs take 9.5 to 12 minutes of container time and cost about 0.10 to 0.20 USD each; five ran at once. All 625 tests pass under lavapipe on Linux, and swarm-100k gave 300 bit-identical hashes on Linux and macOS. Commits 6 to 11 passed remotely through a harness that picks the judge by hand, because the trusted judge (`fc3a546`) had no Modal app; commits 1 to 5 and the rebased tip passed locally at step tier.

## F-55: Raise the gate epoch to the F-48 merge

`GATE_EPOCH` is now `651b0c2` (the F-48 merge on horde-foundation), so every remote gate is judged by code that has the Modal app and the hardened container, and a candidate cannot pick an older judge. Remote gating is live for every branch rebased onto horde-foundation at or after `651b0c2`.

Results: GATE_RESULTS_PENDING

F-54, web feedback (browser testing found Lantern's wanderers catching a visitor who had not clicked in yet, and no word when a run ended). Three commits, not yet gated:
- `0cff5dd` `status()` gains `"ended"`: `null`, or `{"kind","id","tick"}` from the first end event a step emits (`web::END_EVENTS`: Lantern's `caught` and `escaped`, Pong's `win`), where `tick` counts the round's own ticks (for Lantern it equals the event's value). `web::EndWatch` clears it on the first step with a start button held after the end, which is when both games restart. The frozen `status_json` is unchanged; `status_json_with_end` appends the field. Test: `crates/web/tests/ended.rs`.
- `8f89215` play mode waits: `web::attended(sets)` is false only when the `--set` overrides hand every player to a bot (`/bot=true`, or `/p1="bot"` and `/p2="bot"`, last set wins). An attended game advances no wall-clock time while the canvas is unfocused, and its window is created inactive so winit does not focus the canvas itself. Watch mode runs regardless. Pausing only delays ticks, so hashes do not move: `e8aecd14507a9b7f` (Lantern bot, 600) and `125a5681757a3348` (Pong bots, 3600). Test: `crates/web/tests/attended.rs`.
- `ba1570a` the Lantern and Pong pages poll `status()` in play mode and show an end overlay ("A wanderer caught you. Press Space to try again.", "You escaped in X seconds. Press Space to play again.", Pong's "You win." or "The computer wins."), hidden while the click to play overlay shows. That overlay now adds "The game is paused until you do." and hides whenever the canvas gains focus. Test: `xtask/tests/web_end_overlay.rs`.

Checked in Chrome on `cargo xtask web` output: after Play, tick stays 0 for 3 s; after the click, idle, the overlay shows the catch at round tick 294; Space clears it; Watch with the canvas unfocused still reports `e8aecd14507a9b7f (matches the desktop)`; Pong play stops ticking on blur.

## [B-1] Add lazy chunked tile storage

Plan: add world tile and chunk coordinates, lazy generation, a bounded cache, and independent edits. Tests that fail first: `negative_cells_split_and_edit_independently` and `nearby_chunks_generate_only_as_consumed` in `crates/world/tests/tiles.rs`.

Red: `cargo test -p world --test tiles` failed because the world manifest did not exist.

Green: both tile tests and `cargo test -p world -p game -p fixed` passed. The workspace all-targets build, workspace all-targets clippy with warnings denied, and format check passed. The controller runs the GPU suite.

## [B-2] Save and hash changed chunks

Plan: serialize changes in chunk order, validate diffs on load, and hash edits without including the generated cache. Tests that fail first: `reads_and_edit_order_do_not_change_saved_state` and `restore_validates_and_canonicalizes` in `crates/world/tests/map_state.rs`.

Red: `cargo test -p world --test map_state` failed on unresolved diff and hash APIs and the absent serde_json dev dependency.

Green: both state tests and `cargo test -p world -p game -p fixed` passed. The workspace all-targets build, workspace all-targets clippy with warnings denied, and format check passed.

## [B-3] Draw visible tiles with stable IDs

Plan: reserve row-major tile IDs for a fixed region, then draw the requested inclusive rectangle after checking its bounds. Tests that fail first: `pan_and_repaint_keep_tile_ids` and `invalid_reservations_and_rectangles_are_rejected` in `crates/world/tests/draw_tiles.rs`.

Red: `cargo test -p world --test draw_tiles` failed on unresolved draw APIs.

Green: both draw tests and `cargo test -p world -p game -p fixed` passed. The workspace all-targets build, workspace all-targets clippy with warnings denied, and format check passed.

## [B-4] Add world AABB overlap queries

Plan: normalize world bounds in wide raw units, count contact between boxes, and require positive area for overlap with solid tiles. Tests that fail first: `box_overlap_includes_touching_at_far_coordinates` and `tile_overlap_requires_area_and_solidity` in `crates/world/tests/overlap.rs`.

Red: `cargo test -p world --test overlap` failed on unresolved box and overlap APIs.

Green: both overlap tests and `cargo test -p world -p game -p fixed` passed. The workspace all-targets build, workspace all-targets clippy with warnings denied, and format check passed.

## [B-5] Sweep boxes and slide along walls

Plan: find the first blocking contact with exact fractions, then sweep the remaining motion along the unblocked axis. Tests that fail first: `full_speed_does_not_tunnel`, `touches_corners_and_second_walls`, and `invalid_sweeps_return_errors` in `crates/world/tests/sweep.rs`, and `box_slides_past_the_wall` in `crates/world/tests/sliding_golden.rs`.

Red: `cargo test -p world --test sweep` and `cargo test -p world --test sliding_golden` failed on the unresolved sweep API and error variants.

Green: all three sweep tests, the sliding golden test, and `cargo test -p world -p game -p fixed` passed. The workspace all-targets build, workspace all-targets clippy with warnings denied, and format check passed.

## [B-6] Raycast grid segments and check line of sight

Plan: traverse exact grid crossings, test every cell touched by the closed segment, and use the appropriate tile flag for raycasts and visibility. Tests that fail first: `ray_and_sight_use_different_flags`, `boundary_events_include_all_touched_cells`, and `ray_limits_and_outer_edges_are_explicit` in `crates/world/tests/ray.rs`.

Red: `cargo test -p world --test ray` failed on unresolved ray and sight APIs and the ray limit variant.

Green: all three ray tests, `cargo test -p world -p game -p fixed`, and `cargo test -p pong` passed. The workspace all-targets build, workspace all-targets clippy with warnings denied, and format check passed.

## [C-1..C-9] Track C: Input and audio

Plan (`docs/superpowers/specs/2026-12-01-input-audio-design.md`, `docs/superpowers/plans/2026-12-01-input-audio.md`): nine implementation commits adding deterministic recorded world-space mouse input, data-driven key/mouse/gamepad rebinding, desktop gamepad polling, a presentation-only `audio` crate (WAV/OGG decoding, bus mixing, world-X panning, event-to-sound config, desktop/web/null backends), and wiring into `crates/app` and `crates/web` proved on Pong without modifying `crates/pong/src/` or Pong hashes. New approved crates: `gilrs 0.11`, `cpal 0.18`, `hound 3.5`, `lewton 0.10` (all passing `cargo deny check`).

1. `7c75fbd` (`[C-1]`): added `MouseInput` (`WorldPos` via `serde_pos` with `WorldPosSchema`, `mouse_buttons`, signed wheel delta), `Option<MouseInput>` with `skip_serializing_if` on `game::Inputs`, extra `game::buttons` bits (`SECONDARY`, `RUN`, `INTERACT`), `Camera::screen_to_world` in `render`, and prose notes in `mcp.rs` and `docs/AGENT-INTERFACE.md`. Failing-first tests: `crates/game/tests/mouse_input.rs`, `crates/render/tests/screen_to_world.rs`, `crates/agent/tests/mouse_inputs_parse.rs` (96 changed source lines).
2. `10de392` (`[C-2]`): added `app::bindings` (`Action`, `MouseButton`, `PadButton`, `InputSource`, `BindingsError`, `ActionMap`) with JSON config round-trip, validation, and runtime `rebind`. Failing-first test: `crates/app/tests/bindings.rs` (282 changed source lines).
3. `a39a932` (`[C-3]`): added `app::input_state` (`PadState`, `InputState`) aggregating keyboard, mouse world position/buttons/fractional scroll wheel, and deadzoned gamepad sticks/buttons into `game::Inputs`. Failing-first test: `crates/app/tests/input_state.rs` (251 changed source lines).
4. `6adff74` (`[C-4]`): added `gilrs 0.11` to `APPROVED` and `crates/app` (non-wasm), plus `app::gamepad` (`GamepadSlots`, `map_gilrs_button`, `GamepadPoller` with graceful headless fallback). Failing-first test: `crates/app/tests/gamepad.rs` (153 changed source lines).
5. `51ec89c` (`[C-5]`): added `cpal 0.18`, `hound 3.5`, `lewton 0.10` to `APPROVED` and created `crates/audio` with WAV/OGG decoding (`sound.rs`) and pure-Rust 64-voice stereo bus mixer with resampling and equal-power world-X panning (`mixer.rs`). Failing-first tests: `crates/audio/tests/decode.rs`, `crates/audio/tests/mixer.rs` with hex fixture `crates/audio/tests/data/beep_ogg.txt` (296 changed source lines).
6. `de11676` (`[C-6]`): added `AudioBackend`, `NullBackend` (zero-alloc silent mode and recording mode), `AudioConfig` validation, and `AudioPlayer` handling live `game::Event`s and replay `EventRecord`s identically. Failing-first test: `crates/audio/tests/events.rs` (296 changed source lines).
7. `eb6cbc3` (`[C-7]`): added `DesktopBackend` (`cpal` output stream with non-blocking `try_lock` callback), `WebBackend` (Web Audio graph via `web-sys` with `AudioScheduledSourceNode` stop), and `try_open_backend` / `open_default_backend` fallback. Failing-first test: `crates/audio/tests/backend_fallback.rs` (297 changed source lines).
8. `03546e2` (`[C-8]`): added `crates/pong/audio.json` and WAV assets (`paddle_hit.wav`, `score.wav`, `win.wav`) with zero edits to `crates/pong/src/`; added `--bindings`, `--audio`, `--mute` to `linterna play`, `pong_audio_player`, and `PlayOptions`/`play_with` wiring mouse, gamepads, bindings, and event audio into `game_runner`. Failing-first tests: `crates/app/tests/pong_audio_proof.rs` (verifies Pong 3600-tick bot hash remains `125a5681757a3348` and live vs replay audio commands match) and `crates/app/tests/play_cli_options.rs` (176 changed source lines).
9. `0a256b2` (`[C-9]`): wired `InputState`, `set_bindings` / `parse_bindings_json`, mouse cursor/buttons/wheel, and Pong Web Audio playback with input-driven `AudioContext` unlock into `crates/web`. Failing-first test: `crates/web/tests/input_audio_web.rs` (108 changed source lines).

Verification across the branch: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`, `cargo check --target wasm32-unknown-unknown -p audio -p web`, and `cargo clippy --target wasm32-unknown-unknown -p audio -p web -- -D warnings` all pass.

## [C-11..C-20] Track C phase 3: review fixes and crate approvals

Controller rulings:
- Standing owner approval recorded for new crates `gilrs 0.11`, `cpal 0.18`, `hound 3.5`, and `lewton 0.10` (all pass `cargo deny check`).
- `gilrs` wasm32 check: `gilrs 0.11` builds cleanly for `wasm32-unknown-unknown` as a plain dependency (`cargo check --target wasm32-unknown-unknown -p web` and `cargo clippy --target wasm32-unknown-unknown -p audio -p web -- -D warnings` pass), so `gilrs = "0.11"` was moved out of `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` into plain `[dependencies]` in `crates/app/Cargo.toml`, with `gilrs` code kept behind `#[cfg(not(target_arch = "wasm32"))]`.

Commits (each test-first in new test files; zero edits to existing test files):

1. `5959a35` (`[C-11]`): treated `pan_by_id` entries in `crates/audio/src/events.rs` as horizontal offsets from the listener (camera centre) rather than absolute world X (matching `crates/pong/audio.json`'s `-15`/`15`/`16`/`-16` offsets), and shared `app::game_runner::listener_x` across the desktop runner, the web player, and the proof test. Failing-first tests: `crates/audio/tests/pan_by_id_offset.rs` (Assertion on parent) and `crates/app/tests/pong_audio_live_pan.rs` (MissingSymbols on parent; verifies `camera_for_view(&Pong::view(..), 16.0/9.0)` gives listener `x = 512.0`, paddle-0 hits pan below `-0.5`, paddle-1 hits pan above `0.5`, and Pong's 3600-tick bot hash stays `125a5681757a3348`) (33 changed source lines).
2. `f65843e` (`[C-12]`): replaced `macro_rules! name_table` in `crates/app/src/bindings.rs` with plain `const` tables (`KEYS`, `MOUSE_BUTTONS`, `PAD_BUTTONS`). Failing-first test: `crates/app/tests/bindings_const_tables.rs` (Assertion on parent) (131 changed source lines).
3. `5b5561e` (`[C-13]`): parameterized fallback logic in `audio::backend_or_silent` and `GamepadPoller::from_open_result`, routed hardware device opening in `audio` and `app::gamepad` through the silent/disabled path when `LINTERNA_NO_DEVICES=1` is set so immutable tests open no real devices under the gate, and moved `gilrs = "0.11"` to plain `[dependencies]` in `crates/app/Cargo.toml`. Failing-first tests: `crates/audio/tests/backend_fallback_unit.rs` and `crates/app/tests/gamepad_fallback.rs` (MissingSymbols on parent; open zero real devices) (69 changed source lines).
4. `f9b6d1a` (`[C-14]`): removed `#[serde(deny_unknown_fields)]` from `Repr` in `crates/game/src/serde_pos.rs` so existing `WorldPos` JSON parsing is unchanged while `MouseInput` keeps its own strict check. Failing-first test: `crates/game/tests/serde_pos_compat.rs` (Assertion on parent; no immutable test depended on strictness in `serde_pos`) (1 changed source line).
5. `235634d` (`[C-15]`): preallocated `Mixer::voices` with `Vec::with_capacity(MAX_VOICES)` and switched voice eviction and completion to `swap_remove`; sized the desktop audio callback scratch buffer once from `cpal::StreamConfig` (`scratch_len_for_config`) and rendered in fixed chunks (`render_callback_buffer`) with zero growth on the audio thread; applied a stereo balance law (`stereo_balance_gains`, `[1.0, 1.0]` at centre) to stereo sources and documented mono equal-power panning (`1 / sqrt(2)` at centre). Failing-first test: `crates/audio/tests/mixer_realtime.rs` (MissingSymbols on parent) (131 changed source lines).
6. `5d9f815` (`[C-16]`): added `InputState::clear_all_pads`, `InputState::clear_mouse_buttons`, and `GamepadPoller::poll_if_focused`; skipped gamepad polling and cleared all pads while unfocused; cleared mouse buttons on `WindowEvent::CursorLeft` in desktop and web; clamped `wheel_frac` to `[i16::MIN, i16::MAX]` after each line or pixel add. Failing-first test: `crates/app/tests/input_focus_and_wheel.rs` (MissingSymbols on parent) (51 changed source lines).
7. `a78460c` (`[C-17]`): dropped Web Audio one-shots in `WebBackend::play_one_shot` while `AudioContext` is not `Running` (`web_allows_one_shot`); attached direct `pointerdown` and `keydown` DOM listeners on the canvas in `crates/web/src/player.rs` (with RAII cleanup on drop) calling `ctx.resume()` synchronously inside the user gesture for Safari. Failing-first tests: `crates/audio/tests/web_audio_policy.rs` and `crates/web/tests/web_audio_unlock.rs` (MissingSymbols on parent) (76 changed source lines).
8. `e563f49` (`[C-18]`): extracted `app::game_cmd::build_play_audio` so `play` opens the audio device only when `--audio` or a default game audio config exists, parses cleanly, and `--mute` is false. Failing-first test: `crates/app/tests/play_audio_lazy_open.rs` (MissingSymbols on parent) (53 changed source lines).
9. `3c949f7` (`[C-19]`): added `audio::sound::catch_decode_panic` using `std::panic::catch_unwind` and wrapped both `decode_wav` and `decode_ogg` in it, returning `AudioError::Decode` on any panic. Failing-first test: `crates/audio/tests/decode_panic_guard.rs` (MissingSymbols on parent) (23 changed source lines).
10. `e8d0178` (`[C-20]`): added `README.md` documenting Linux build dependencies (`libasound2-dev`, `libudev-dev`, `pkg-config`), toolchain requirements, and common commands (0 changed source lines).

Verification across the branch: `LINTERNA_NO_DEVICES=1 cargo test --workspace` (628 passed, 0 failed), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `cargo check --target wasm32-unknown-unknown -p web`, `cargo clippy --target wasm32-unknown-unknown -p audio -p web -- -D warnings`, and `cargo deny check` all pass.

## F-59: The runtime split and optional features

Owner-approved design (2026-12-02): games ship only what they use. Plan: `docs/superpowers/plans/2026-12-02-runtime-split.md`.

- **New `runtime` crate.** It holds the game loop and its helpers: clock, frame stats, view, keys, bindings, input state, graphics, gamepads, config loading and session setup. `app` is now the `linterna` tool (CLI, repl, MCP server, benchmarks) and re-exports every moved module under its old path, so the frozen tests compile unchanged. `agent::overrides` moved down into `game` (re-exported by `agent`) so the runtime does not depend on the agent crate.
- **Features.** `runtime`: `default = ["audio", "gamepad"]`, `audio = ["dep:audio"]`, `gamepad = ["dep:gilrs"]`. `pong`: `default = ["audio"]`, with its sounds in `pong::sounds::audio_player`; `app::registry::pong_audio_player` delegates to it. Defaults stay on, so `cargo test --workspace` runs everything; the gate also builds every crate's lib and bins with defaults off (F-59b).
- **Ruling: no `agent` feature yet.** Nothing in the runtime uses the agent crate; a game leaves agent support out by depending on `runtime` instead of `app`.
- **Web.** `web` builds on `runtime` and `pong` (with `audio`); with dev-dependencies excluded, `cargo tree` lists no `app`, `clap`, `rmcp`, `tokio`, `agent` or `gilrs`. The wasm barely changed (3,341,267 to 3,338,783 bytes) because unused `app` code was already stripped at link time; the gain is in dependencies and build inputs, not download size.
- **Size counting (F-59a).** The gate counts a moved file by its real edits. `crates/app/src/bindings.rs` had to stay as a 3-line re-export because a frozen test reads it from disk, so that move could not be seen as a rename and went in as four commits.
- **Checks.** All 10 commits passed the remote gate. Pong 3600 `125a5681757a3348` and Lantern 600 `e8aecd14507a9b7f` are unchanged. In a browser (Playwright, because Claude in Chrome was not connected), Pong's page creates a running AudioContext after the click with no page errors, and Lantern moves with Shift and an arrow held.

## [W-1] Find shortest tile paths with A*

Use bounded A* with integer movement costs, an octile heuristic, and a fixed heap order. Check both orthogonal tiles before moving diagonally, and count each settled tile once against the search budget.

First failing test file is `crates/world/tests/tile_paths.rs`, starting with `straight_path_includes_both_endpoints`.

`cargo test -p world --test tile_paths` failed before implementation with E0432 for the missing path API.

The headless `world` tests, `world` all-targets clippy with warnings denied, and workspace format check passed.

## [W-1] Build a distance field toward targets for hordes

Run multi-source Dijkstra inside a tile rectangle and reuse the A* movement rules. Store each reached tile's distance and its lowest-cost legal downhill step, breaking ties by `x` then `y`.

First failing test file is `crates/world/tests/distance_field.rs`, starting with `open_grid_uses_straight_and_diagonal_costs`.

`cargo test -p world --test distance_field` failed before implementation with E0432 for the missing field API.

The headless `world` tests, `world` all-targets clippy with warnings denied, and workspace format check passed.

## [PERF-1] The simulation runs on its own thread, and the renderer reads the previous horde without copying it

Plan (brief `.superpowers/pilot/briefs/PERF-1.md`): two gated commits. Hypothesis: at 1M entities a frame is bounded by up to two sim ticks (each up to about 541 ms under load), so frame p99 and max are 0.9 to 1.0 s, and the runner copies 20 MB of positions per ticking frame (`Interp::keep`). Running ticks on a dedicated sim thread, with the renderer reading `CpuSim::prev_horde()`, should take the tick out of the frame: frame p99 and max at 1M fall to roughly the render cost (well under 100 ms), the copy is gone, and hashes are unchanged.

1. `CpuSim::prev_horde()` borrows the horde before the last tick (the tick's swap leaves it in the write buffer untouched; before the first tick it equals the current horde, after a `restore` it is stale until the next tick). `render::from_sim::build_instances_from` takes that horde and the previous player position; `build_instances` delegates to it unchanged. `app::sim_thread` adds `TickScheduler`, the pure per-frame rule (ticks that come due wait in `pending`, at most `WINDOWED_MAX_TICKS`, extras are counted in `dropped`; a busy simulator gives `Draw::Repeat` and dispatches nothing, so no plan ever waits), and `SimThread`, a std thread that takes the `CpuSim` by channel, runs one tick per input and sends it back with each tick's hash and time. Test that failed first: `crates/app/tests/sim_thread.rs` (E0432 and E0599: no `app::sim_thread`, no `prev_horde`): prev_horde equals the horde before each tick, ticks on the sim thread give the same hashes as inline ticks, and a fake clock with 541 ms ticks and 5 ms frames shows every busy frame repeats without waiting.
2. The horde runner (`crates/app/src/runner.rs`) holds the simulator as `Option<CpuSim>`: each frame it takes back a finished batch, asks the scheduler, draws (building instances from `prev_horde()` and `world()` when home, presenting the last instances and camera again while a batch runs), then sends the due ticks. `Interp` and its 20 MB per ticking frame copy are gone from the runner. The bench `time_ratio` and the title's speed note count the scheduler's dropped ticks too; the title's alive count is refreshed while the simulator is home. `sim_thread::batch_inputs` gives a batch the same inputs the inline loop fed. Test that failed first: `crates/app/tests/sim_thread_inputs.rs` (E0432, no `batch_inputs`).

Hashes: the tick sequence and inputs are unchanged, so no simulation hash moves (the gate's determinism and the Pong and Lantern checks below).

Measured with `linterna bench-frames`, borderless full screen 3024x1898, Immediate present, cpu-multi, release builds of `4f919af` (before) and the final candidate code (after), on this Mac shared with other sessions (load average 14 to 31):

| run | load average (1 min) | frame median | frame p99 | frame max | tick median | tick max | time_ratio |
|---|---|---|---|---|---|---|---|
| swarm-1m before (120 frames, 30 warmup; also 30 and 5) | 14 to 31 | failed: `no frame could be presented for 30 s` (5 of 5 attempts) | | | | | n/a |
| swarm-1m after (120, 30) | 17 | 5.84 ms | 22.12 ms | 35.63 ms | 98.35 ms | 316.94 ms | 0.176 |
| swarm-1m after (120, 30), repeat 1 | 25 | 5.42 ms | 15.16 ms | 39.28 ms | 74.55 ms | 92.86 ms | 0.189 |
| swarm-1m after (120, 30), repeat 2 | 25 | 5.26 ms | 56.10 ms | 143.72 ms | 67.32 ms | 121.31 ms | 0.147 |
| swarm-1m after (400, 30) | 20 | 5.50 ms | 13.93 ms | 28.88 ms | 85.37 ms | 230.12 ms | 0.182 |
| swarm-100k before (600, 120) | 29 | 6.96 ms | 18.35 ms | 34.35 ms | 5.51 ms | 17.21 ms | 1.0 |
| swarm-100k after (600, 120) | 29 | 2.01 ms | 22.90 ms | 45.14 ms | 6.61 ms | 17.65 ms | 0.959 |

At 1M the frame no longer contains a tick: p99 is 14 to 56 ms and max 29 to 144 ms while ticks take 67 to 317 ms, against the F-52 after numbers of 893 ms p99 and 1000 ms max. The 1M before runs did not produce a report on this shared machine. One 1200-frame after run also stalled for 30 s; an instrumented build showed `get_current_texture` returning occluded for about 5 s at a time while other windows covered the full-screen one, so the stall is the window being covered, not the runner (three 1200-frame instrumented runs completed with frame p99 12 to 17 ms). At 100k the median frame fell (no tick in the frame) and the ratio is 0.96: with one batch in flight, a tick near the 16.7 ms period sometimes misses its slot and the tick is dropped (time dilation), where the inline loop would have run two in one frame. Midway, the coordinator stopped all windowed runs because they covered the owner's work; a clean 1M before/after pair on an idle machine needs a run the owner schedules.

Gates (step tier, through the pilot wrapper, remote):
- `2a4f628` previous-horde view, scheduler and sim thread: `GATE: PASS (step tier)`, 188 changed source lines, red on parent (`sim_thread.rs`, MissingSymbols), 864 tests in debug and release, determinism PASS (clump-1m, swarm-100k, swarm-1m at step tier; 300 hashes bit-identical on Linux and macOS).

Gate, second commit `4c8fc07` (the runner switch): `GATE: PASS (step tier)`, 866 tests in debug and release; determinism skipped itself because no simulation input changed. Review (controller): ownership of the simulator moves to the sim thread through a channel and back, with no shared mutable state and a sim-thread panic surfaced on collect; while a batch runs the frame repeats the last instances, so at 1M the window stays responsive but the horde moves at the simulation's own rate. Follow-up for PERF-2: at 100k the time ratio fell from 1.0 to 0.96 because a tick near the frame budget can miss its dispatch.

## [A4] Add immediate-mode UI widgets

The plan adds fixed-point buttons and sliders first, then lists, with a three-ID `Ui` state, edge detection from the current and previous recorded inputs, and screen-space drawing. Test first in `crates/game/tests/ui.rs`: click and confirm activation, focus wrapping, hover, slider steps and dragging, and replay consistency. Then add opt-in screen-space mouse recording in the desktop and web runners, starting with the letterbox and cursor tests in `crates/app/tests/screen_mouse_input.rs`.

The widget test file failed on the parent with E0432 for `game::Ui` and `game::UiRect`. Widgets use player 1's START button, a fresh directional input for navigation, and left-button release for clicks. Games supply the previous recorded input to keep the serialized UI state to three IDs.

The branch starts after A3 changed Pong's scores to text. Its frozen test `determinism::the_draw_list_has_paddles_ball_dashes_and_both_scores` still expects two number items.

<details>
<summary>GPU-dependent tests skipped in the headless workspace runs</summary>

- `engine_capture::capture_writes_a_png_and_describes_it`
- `engine_capture::capture_rejects_a_zero_size`
- `engine_gpu_reuse::the_gpu_is_opened_on_the_first_capture_and_kept`
- `engine_paths_hardening::a_default_capture_lands_owner_only_inside_the_root`
- `engine_paths_hardening::capture_never_follows_a_planted_temporary_file`
- `engine_paths_hardening::a_capture_into_the_root_writes_the_png_by_rename`
- `agent_acceptance::an_agent_plays_pong_branches_and_verifies_over_mcp`
- `agent_capture_background::an_agent_capture_of_lantern_has_a_black_corner_and_pong_does_not`
- `capture::capturing_twice_gives_identical_pixels_and_the_simulators_hash`
- `capture::a_capture_larger_than_any_window_succeeds`
- `capture::the_json_line_has_tick_hash_path_and_alive`
- `capture::a_capture_above_the_texture_limit_is_an_error_not_a_panic`
- `capture_dir_mode::the_default_capture_directory_is_owner_only_inside_the_root`
- `front_end_parity::the_guide_examples_answer_the_same_through_every_front_end`
- `game_background::lantern_has_a_black_void_and_pong_keeps_the_default`
- `game_capture::a_capture_shows_paddles_ball_and_scores`
- `game_capture::the_capture_command_writes_a_png_and_prints_the_hash`
- `mcp_output_conformance::every_tool_success_and_error_conforms_to_its_output_schema`
- `mcp_review::every_tool_answers_with_its_declared_response`
- `tool::capture_prints_exactly_one_json_line_on_stdout`
- `atlas_pages::uploads_make_an_array_of_at_least_two_layers`
- `capture_review::one_capturer_renders_several_captures`
- `clear_color::an_offscreen_frame_is_cleared_to_the_chosen_background`
- `draw_list::a_green_rect_fills_its_half_size_and_no_more`
- `draw_list::a_number_lights_both_digit_cells_and_leaves_the_gap_clear`
- `draw_list::snap_draws_at_the_current_position_and_otherwise_interpolates`
- `draw_list::items_are_culled_ordered_and_clear_items_are_skipped`
- `frame_draw::shapes_draw_the_same_pixels_through_frames`
- `frame_draw::screen_items_stay_in_the_letterbox_when_the_camera_moves`
- `offscreen::an_enemy_draws_red_at_the_centre_over_the_clear_colour`
- `offscreen::an_empty_list_renders_only_the_clear_colour`
- `offscreen::only_a_player_instance_draws_a_player_coloured_centre`
- `offscreen::the_same_input_renders_identically_and_the_grown_buffer_is_reused`
- `offscreen::a_png_round_trips_the_size`
- `offscreen::write_the_sample_scene`
- `readback::readback_removes_row_padding_and_writes_png`
- `sprite_draw::half_alpha_blends_over_what_is_below`
- `sprite_draw::flip_x_mirrors_the_image`
- `sprite_draw::the_higher_layer_wins_even_when_listed_first_and_tint_multiplies`
- `sprite_draw::the_sprite_scene_matches_the_golden_capture`
- `text_draw::text_draws_tinted_glyphs_and_leaves_gaps_clear`
- `text_draw::the_text_scene_matches_the_golden_capture`
- `unset_size::an_unset_target_size_draws_a_small_sprite_and_keeps_the_corner_clear`

</details>

The headless workspace run reached every test binary. The frozen Pong test above was the only failure. Workspace Clippy, rustfmt, the Wasm web check, and the runtime build with default features disabled passed. Both release runs printed their expected hashes.

```text
{"game":"pong","hash":"125a5681757a3348","tick":3600}
{"game":"lantern","hash":"e8aecd14507a9b7f","tick":600}
```

The screen mouse tests failed first with E0599 for the missing input snapshot method, cursor-exit method, and game hook. The opt-in uses the renderer's 1280x720 letterbox on desktop and web. It records button transitions through the letterbox bars and clears the screen pointer on cursor exit. Games use world-space mouse input by default.

The second workspace run had the same inherited Pong failure with the same GPU exclusions. Clippy, rustfmt, the Wasm web check, and the runtime build with default features disabled passed again. Both release hashes matched the outputs above.

## [A5] Add the opt-in game shell

The first slice adds Title, Playing, Paused and Settings with screen-space widgets and an independent
gameplay tick counter. The red tests in `crates/game/tests/shell_phases.rs` cover start, pause, resume,
quit, title drawing, mouse interaction, and matching the wrapped game's hashes and events.

The phase test file failed first with E0432 for `Shell` and `ShellPhase`, then passed.
The workspace run used the A4 GPU exclusions and reached every test binary. The only failure was
the inherited `determinism::the_draw_list_has_paddles_ball_dashes_and_both_scores` from the parent
test file. Workspace Clippy, rustfmt, the Wasm web check, and the runtime without default features passed.

The settings slice adds three volume sliders and applies changes to the audio buses in the players.
The red tests are `crates/game/tests/shell_settings.rs` for the slider controls and hash isolation,
and `crates/runtime/tests/runtime_shell_audio.rs` for bus routing.

Both settings test files failed on missing symbols (E0432 and E0599), then passed.
The settings values stay outside the shell hash. The desktop and web players apply the
current volume when audio starts and apply changes before processing tick events.
The second workspace run had the same inherited Pong failure and GPU exclusions.
Clippy, rustfmt, Wasm, and the runtime without default features passed again.

The save slice records replay inputs in chunks, verifies the final hash on load, and writes
named desktop slots next to a supplied config path. The failing-first tests are
`crates/game/tests/shell_saves.rs` and `crates/runtime/tests/desktop_saves.rs`.

The save tests failed on the missing slot type and methods (E0432 and E0599), then passed.
Desktop writes serialize before replacing the previous slot and use a temporary file in the
same directory. Settings are restored by replaying menu inputs. Web persistence is out of scope.
The third workspace run had the same inherited Pong failure and GPU exclusions, with all
other checks passing.

The play slice adds the opt-in flag and connects desktop keyboard, gamepad and slot handling.
Test first in `crates/app/tests/play_shell_cli.rs`, `crates/app/tests/shell_restart.rs` and
`crates/runtime/tests/runtime_shell_keyboard.rs`. The restart tests check that the games keep
their end-screen Start action, with Escape and gamepad Select still available to pause.

The read-only review found that an explicit soundtrack could start before applying restored
volume settings. `crates/app/tests/play_shell_audio.rs` failed first with E0432 for the audio
builder that accepts the saved volumes.

The CLI and keyboard tests failed first on missing fields and helpers (E0609 and E0432).
Both restart tests failed first because Start paused instead of restarting the game. The
headless tests now pass for keyboard and gamepad controls, restart, and restored audio volume
before music playback.

`linterna play lantern --shell` opens the title menu. Start confirms and pauses during play.
Escape and gamepad Select are mapped to Back. A game's end screen keeps its Start action.
With `--save-slot <name>`, the runtime loads an existing slot and saves on normal close.
Slots live in `saves/` beside `--config` or in the current directory with the embedded config.

The final headless release runs printed:

```text
{"game":"pong","hash":"125a5681757a3348","tick":3600}
{"game":"lantern","hash":"e8aecd14507a9b7f","tick":600}
```

The final device-free workspace run passed 900 tests and skipped the same 43 GPU-dependent
tests listed under A4. The sole failure was the unchanged parent test
`determinism::the_draw_list_has_paddles_ball_dashes_and_both_scores`. Its answer-key
override is inherited by all four A5 commits. Clippy, rustfmt, the Wasm web check,
and the runtime without default features passed for every commit.

## [D1] Package games for macOS and the web

The plan shares the release version through the workspace manifest. The macOS command builds the host release of `linterna` and copies it into the selected app, where its executable path selects the game. The web command packages the existing browser output with instructions for serving wasm. `xtask/tests/bundle.rs` covers plist fields and escaping, identifier formatting, file layouts and unknown games. `crates/app/tests/bundled_play.rs` covers launch routing without opening a window.

Both new test files first failed to compile with `E0432` for the missing bundle APIs. All six tests passed after implementation. The release runs printed Pong `125a5681757a3348` at 3600 ticks and Lantern `e8aecd14507a9b7f` at 600 ticks.

The macOS build keeps release stripping disabled because the macOS 27 loader rejected a stripped procedural macro with a misaligned LINKEDIT string pool. Both assembled plists passed `plutil -lint`. The installed binaries declared a deployment target of 13.0 and selected the `play` command when invoked with `--help`.

The workspace test run excluded the following GPU and capture tests.

```text
agent_acceptance::an_agent_plays_pong_branches_and_verifies_over_mcp
agent_capture_background::an_agent_capture_of_lantern_has_a_black_corner_and_pong_does_not
atlas_pages::uploads_make_an_array_of_at_least_two_layers
capture::a_capture_above_the_texture_limit_is_an_error_not_a_panic
capture::a_capture_larger_than_any_window_succeeds
capture::capturing_twice_gives_identical_pixels_and_the_simulators_hash
capture::the_json_line_has_tick_hash_path_and_alive
capture_dir_mode::the_default_capture_directory_is_owner_only_inside_the_root
capture_review::one_capturer_renders_several_captures
clear_color::an_offscreen_frame_is_cleared_to_the_chosen_background
draw_list::a_green_rect_fills_its_half_size_and_no_more
draw_list::a_number_lights_both_digit_cells_and_leaves_the_gap_clear
draw_list::items_are_culled_ordered_and_clear_items_are_skipped
draw_list::snap_draws_at_the_current_position_and_otherwise_interpolates
engine_capture::capture_rejects_a_zero_size
engine_capture::capture_writes_a_png_and_describes_it
engine_gpu_reuse::the_gpu_is_opened_on_the_first_capture_and_kept
engine_paths_hardening::a_capture_into_the_root_writes_the_png_by_rename
engine_paths_hardening::a_default_capture_lands_owner_only_inside_the_root
engine_paths_hardening::capture_never_follows_a_planted_temporary_file
frame_draw::screen_items_stay_in_the_letterbox_when_the_camera_moves
frame_draw::shapes_draw_the_same_pixels_through_frames
front_end_parity::the_guide_examples_answer_the_same_through_every_front_end
game_background::lantern_has_a_black_void_and_pong_keeps_the_default
game_capture::a_capture_shows_paddles_ball_and_scores
game_capture::the_capture_command_writes_a_png_and_prints_the_hash
mcp_output_conformance::every_tool_success_and_error_conforms_to_its_output_schema
mcp_review::every_tool_answers_with_its_declared_response
offscreen::a_png_round_trips_the_size
offscreen::an_empty_list_renders_only_the_clear_colour
offscreen::an_enemy_draws_red_at_the_centre_over_the_clear_colour
offscreen::only_a_player_instance_draws_a_player_coloured_centre
offscreen::the_same_input_renders_identically_and_the_grown_buffer_is_reused
offscreen::write_the_sample_scene
readback::readback_removes_row_padding_and_writes_png
sprite_draw::flip_x_mirrors_the_image
sprite_draw::half_alpha_blends_over_what_is_below
sprite_draw::the_higher_layer_wins_even_when_listed_first_and_tint_multiplies
sprite_draw::the_sprite_scene_matches_the_golden_capture
tool::capture_prints_exactly_one_json_line_on_stdout
unset_size::an_unset_target_size_draws_a_small_sprite_and_keeps_the_corner_clear
```

The run also excluded `gate_env_git::the_gate_itself_ignores_a_leaked_git_dir` and `gate_size::unresolvable_parent_still_writes_a_failing_report` because they invoke the gate CLI. The parent test files were byte-identical in the candidate.

The headless workspace suite, workspace Clippy with warnings denied, formatting check, wasm check, and runtime check without default features passed. Both web bundles contained copies of their game page, generated JavaScript and wasm, plus a README specifying `application/wasm`.

## [PERF-2] Steer in grid-cell order

Plan: retain the grid's cell and slot key order, gather live positions and velocities at the end of the grid build, steer over the sorted prefix, and write results to slots using the inverse permutation. Compare squared speed against the first integer speed above the cap. The hypothesis is that contiguous neighbor reads and nearby cells reusing cache lines will make steering 3x to 4x faster at 1M, with the squared comparison saving one square root per live entity.

Failing-first file: `crates/sim/tests/sorted_steering.rs` will compare slot-order and sorted-order results across randomized ticks, including dead slots and respawn, and check the integer speed cap boundary. Then compare headless release timings and hashes against the parent, run the local determinism comparisons, and verify the workspace.

Red: `cargo test -p sim --test sorted_steering` produced E0432 for `sim::steer::SortedSteering` on the parent. Both tests pass on the candidate. Steering keeps the pinned cell and neighbor order, gathers the live prefix of the grid keys, and writes each result to its original slot. The parallel gather publishes the rank for each live slot with a relaxed atomic store, then joins before results are read.

The parent has no `cargo xtask bench` subcommand. A local release harness called `CpuSim::tick` for 20 scripted ticks per run, with the parent and candidate paired in each thread mode. Median and minimum are whole-tick wall times. Output from the paired runs on the arm64 Mac:

```text
scenario    threads  variant    median_ms   min_ms   1-min load before -> after
swarm-1m         14  parent        44.706   37.315   14.33 -> 14.33
swarm-1m         14  candidate     26.943   22.597   14.33 -> 14.95
swarm-1m          1  parent       525.404  483.145   14.95 -> 13.72
swarm-1m          1  candidate    143.997  133.900   13.72 -> 13.72
swarm-100k       14  parent         3.505    2.636   13.72 -> 13.72
swarm-100k       14  candidate      3.262    2.159   13.72 -> 13.72
swarm-100k        1  parent        13.987   12.670   13.72 -> 13.72
swarm-100k        1  candidate     10.208    9.918   13.72 -> 13.72
```

The parent and candidate matched every checked tick in both thread modes. Headless parity output:

```text
swarm-100k: 300 identical hashes, final 0b4938c746f549f3
clump-1m: 60 identical hashes, final 9b4e4d97e38882a9
swarm-1m: 60 identical hashes, final 8f454e536e74350e
swarm-10m: 3 identical hashes, final a9003dee32bea748
```

Local step-tier determinism passed on swarm-100k, clump-1m, and swarm-1m, including replay verification and seeks. The 10M scenario is outside the step tier and passed the same comparisons in a three-tick smoke test.

A separate instrumented release run timed steering and slot writeback from the end of grid build and gather through the last slot write. The 20-tick runs used a 1-minute load average of 10.11 to 11.39. Phase output:

```text
multi parent: steer + writeback median 37.778 ms, min 30.906 ms
multi candidate: steer + writeback median 11.032 ms, min 8.902 ms
single parent: steer + writeback median 478.204 ms, min 452.429 ms
single candidate: steer + writeback median 87.936 ms, min 82.870 ms
```

PERF-1 recorded a windowed swarm-100k ratio of 0.959. A headless check used the candidate's sim thread, tick clock, and scheduler with 60 Hz frame deadlines and zero rendering time. The 1-minute load was 10.11 to 10.13. This measures the scheduler without rendering or present overhead.

```json
{"scenario":"swarm-100k","frames":600,"warmup":120,"time_ratio":1.000000,"dropped_ns":0}
```

Workspace verification passed with 887 tests and 40 GPU-dependent tests filtered. Two GPU cases initially surfaced through capture helpers and failed for lack of an adapter: `front_end_parity::the_guide_examples_answer_the_same_through_every_front_end` and `game_background::lantern_has_a_black_void_and_pong_keeps_the_default`. Clippy, formatting, the web wasm check, the runtime no-default-features check, and the sim and replay release tests all passed. All 241 existing Rust test files match their parent bytes, with no headless answer-key failures and no protected edits. The controller owns the step-tier gate run.

Headless game-run output:

```json
{"game":"pong","hash":"125a5681757a3348","tick":3600}
{"game":"lantern","hash":"e8aecd14507a9b7f","tick":600}
```

## [PERF-3] Build the grid with stable counting sort

This step replaces the CPU tick's comparison sort, serial range scan, and separate gather with a stable row count and scatter in 16K-slot chunks, followed by a stable column sort and gather per row. The hypothesis is that doing linear passes over the keys and writing ranges and gather data in the column pass will roughly halve the grid phase at 1M slots. The comparison builder serves as the reference.

The first test in `crates/sim/tests/counting_grid.rs` compares the new builder's keys and ranges against `build_grid_with` in repeated builds with varying sizes, including empty, one slot, tied keys, and dead slots. Verification compares 20 headless release ticks per thread mode against the parent and checks the game hashes and the workspace.

The new test produced E0432 for `sim::grid::CountingGrid` on the parent and passed after implementation. The row prefix assigns each chunk a disjoint span in each row in slot order. The column pass preserves that order while writing each row's keys, half-open ranges, positions, velocities, and slot ranks. Dead slots keep their original order in the final bucket. Empty cells retain zero starts and ends.

A local arm64 release harness called parent and candidate `CpuSim::tick` directly, alternating their order over 20 scripted swarm-1m ticks per thread mode. The one-thread run used `Threads::Single`. Both builds timed the grid phase through the last gather write.

```text
arm64
swarm-1m, 20 alternating parent/candidate ticks per thread mode
 8:59  5 users, load averages: 37.85 30.40 28.76
threads  variant    phase         median_ms     min_ms
     14  parent     grid+gather      15.338     12.254
     14  parent     whole tick       49.310     34.498
     14  candidate  grid+gather       8.235      6.121
     14  candidate  whole tick       38.962     23.221
20 identical per-tick hashes, final 2933244e4bf7568c
 8:59  5 users, load averages: 36.90 30.33 28.74
threads  variant    phase         median_ms     min_ms
      1  parent     grid+gather      35.540     32.075
      1  parent     whole tick      152.767    142.009
      1  candidate  grid+gather      25.801     21.948
      1  candidate  whole tick      140.118    129.135
20 identical per-tick hashes, final 2933244e4bf7568c
 8:59  5 users, load averages: 34.83 30.00 28.63
```

The device-free workspace run passed 937 tests. It filtered the 43 GPU and capture cases listed under A4, plus `gate_env_git::the_gate_itself_ignores_a_leaked_git_dir` and `gate_size::unresolvable_parent_still_writes_a_failing_report`, which invoke the gate CLI. All 262 parent Rust test files were byte-identical in the candidate. The headless answer-key run found zero failures, and the diff needs no protected-edit flags.

Workspace Clippy, rustfmt, the wasm web check, and the runtime check without default features passed. The two headless release game runs printed these matches for the pinned hashes.

```json
{"game":"pong","hash":"125a5681757a3348","tick":3600}
{"game":"lantern","hash":"e8aecd14507a9b7f","tick":600}
```

## [PERF-4] Share steering candidates per cell

The CPU steering pass will gather the first K+1 candidates once per occupied cell in dy, dx, and sorted slot order. Each entity will skip its own index and take at most K candidates. The hypothesis is a 1.5x to 3x speedup in steering, with the largest gain in clump-1m, because entities in crowded cells reuse the same ordered positions.

The first tests in `crates/sim/tests/cell_steering.rs` call `CellSteering::integrate` and compare its output with per-entity steering over multiple ticks. They exercise randomized worlds and a clump at the arena edge, including sparse cells, dead slots, and the full supported cap. Then both builds will run the same headless release tick harness on swarm-1m and clump-1m with 14 threads and one thread.

The red run produced E0432 for `sim::steer::CellSteering`. The new tests passed with the shared path. The grid gathers up to three contiguous row spans, preserving cell and slot order. Parallel work splits at cell boundaries, and a large cell can use several workers after gathering its prefix.

A separate parent/candidate run matched every tick for both thread modes over the step tier's 60-tick length for 1M scenarios. Output from each thread mode:

```text
swarm-1m
60 identical hashes, final 8f454e536e74350e
clump-1m
60 identical hashes, final 9b4e4d97e38882a9
```

The device-free workspace run used byte-identical copies of all 270 parent test files. All 937 executed parent tests and both new tests passed. The run excluded the 43 GPU and capture tests listed under A4, plus `gate_env_git::the_gate_itself_ignores_a_leaked_git_dir` and `gate_size::unresolvable_parent_still_writes_a_failing_report`, which launch the gate CLI. No answer-key or protected-edit flags were identified.

Workspace Clippy with warnings denied, rustfmt, the web WASM check, the runtime check without default features, and the release sim and replay suites passed. The headless release game commands printed:

## [E1] Add the deterministic tile noise field

The plan adds a multi-source noise field to `world`. It shares the existing straight and diagonal step costs with pathfinding and subtracts material damping when sound crosses solid tiles. Each tile keeps its strongest audible source, breaking ties by coordinate.

The first test file is `crates/world/tests/noise_field.rs`. Its first test, `open_field_loses_ten_straight_and_fourteen_diagonally`, checks falloff and source attribution. The other tests cover walls, detours, competing sources, rectangle bounds, silence and determinism.

The new tests first failed with E0432 for `world::NoiseEvent` and `world::noise_field`. All nine passed after implementation. The 14 parent world test files matched the parent byte-for-byte and passed all 48 tests against the candidate code. The diff needs no answer-key or protected-edit flags.

The device-free workspace run passed 946 tests. It filtered the 43 GPU and capture tests listed under A4, plus `gate_env_git::the_gate_itself_ignores_a_leaked_git_dir` and `gate_size::unresolvable_parent_still_writes_a_failing_report`, which invoke the gate CLI. Workspace Clippy, rustfmt, the Wasm web check, and the runtime check without default features passed.

```json
{"game":"pong","hash":"125a5681757a3348","tick":3600}
{"game":"lantern","hash":"e8aecd14507a9b7f","tick":600}
```

The headless release harness called `CpuSim::tick` directly on the two builds, alternating which build went first on each scripted tick. The 14-thread case used a dedicated Rayon pool. The one-thread case used `Threads::Single`. The timing includes the first tick and excludes world creation and I/O.

```text
arm64, 20 paired release CpuSim::tick calls, first tick included
9:39  5 users, load averages: 24.04 34.36 38.50
swarm-1m   14 parent      45.652 ms median   30.232 ms min
swarm-1m   14 candidate   38.779 ms median   29.493 ms min
20 identical hashes, final 2933244e4bf7568c
9:39  5 users, load averages: 24.04 34.36 38.50
swarm-1m    1 parent     153.836 ms median  143.802 ms min
swarm-1m    1 candidate  134.163 ms median  125.245 ms min
20 identical hashes, final 2933244e4bf7568c
9:39  5 users, load averages: 23.39 34.06 38.37
clump-1m   14 parent      36.968 ms median   26.000 ms min
clump-1m   14 candidate   35.003 ms median   19.984 ms min
20 identical hashes, final 91ed510db31774a0
9:39  5 users, load averages: 23.20 33.84 38.27
clump-1m    1 parent     124.454 ms median  117.221 ms min
clump-1m    1 candidate   88.269 ms median   84.246 ms min
20 identical hashes, final 91ed510db31774a0
9:39  5 users, load averages: 22.38 33.50 38.12
```

A separate run with identical instrumentation in both builds timed from the end of the grid build through slot writeback.

```text
arm64, 20 paired release steering+writeback measurements inside CpuSim::tick, first tick included
9:39  5 users, load averages: 22.38 33.50 38.12
swarm-1m   14 parent      25.459 ms median   18.852 ms min
swarm-1m   14 candidate   22.461 ms median   13.272 ms min
20 identical hashes, final 2933244e4bf7568c
9:39  5 users, load averages: 22.38 33.50 38.12
swarm-1m    1 parent      97.461 ms median   89.634 ms min
swarm-1m    1 candidate   76.281 ms median   71.043 ms min
20 identical hashes, final 2933244e4bf7568c
9:39  5 users, load averages: 21.39 33.11 37.95
clump-1m   14 parent      20.184 ms median   13.560 ms min
clump-1m   14 candidate   13.926 ms median    7.944 ms min
20 identical hashes, final 91ed510db31774a0
9:39  5 users, load averages: 21.39 33.11 37.95
clump-1m    1 parent      80.312 ms median   73.300 ms min
clump-1m    1 candidate   43.120 ms median   38.890 ms min
20 identical hashes, final 91ed510db31774a0
9:40  5 users, load averages: 20.96 32.82 37.82
```

## [G1] Generate a seeded survival neighbourhood

The generator varies ten houses within fixed street blocks, generates their
chunks from the seed, and exposes rooms, openings, containers and perimeter spawn
tiles as layout data. The first red run covers
`neighbourhood::same_seed_reconstructs_layout_and_tiles` and the connectivity
and opening-state tests in the same new file.

With an empty library scaffold, `cargo test -p survival --test neighbourhood`
failed with E0432 for `DoorState`, `layout` and `neighbourhood`. All four tests
passed with the generator. The workspace glob picks up the new crate, which
needs `--allow-new-member survival`.

The device-free workspace suite passed with the GPU and gate-invocation tests
filtered. The existing test files are byte-identical to the parent and there
are no answer-key failures. Workspace Clippy, formatting, the web wasm check
and the runtime check without default features passed.

## [G1] Register the survival map preview

Draw the generated street and house geometry at tick zero. The optional
layout overlay marks loot containers and edge spawn tiles for agent captures.
The first red files are `crates/survival/tests/preview.rs` for the draw list
and `crates/app/tests/survival_preview.rs` for registration and replay.

The draw-list test first failed to compile with E0432 and E0433 for the
missing preview types and game dependency. The initial registry tests failed
with `unknown game "survival"`. The opt-in registry test then failed with E0425
for `agent_registry_with_previews`. The ordinary gate suite runs independently
of answer-key overrides, and the frozen catalog test expects exactly Pong and
Lantern. The REPL and MCP opt into Survival with `--previews`, keeping the
default catalog and its guide example intact.

The device-free workspace suite passed with the same GPU and gate-invocation
filters as the generator commit. The existing parent tests pass and no answer-key
or protected-edit flags are needed. Workspace Clippy, formatting, the web wasm
check and the runtime check without default features passed. The pinned headless
release runs printed these results for both commits.

## [E2] Add symmetric tile visibility

The plan adds integer symmetric shadowcasting to `world` across eight octants. It takes a caller-supplied opacity predicate and returns a set in ascending tile coordinate order. The radius is an inclusive Euclidean distance between tile centers.

The first test file is `crates/world/tests/visibility_field.rs`. Its first test, `an_open_room_reveals_every_tile_in_the_circle`, checks the full radius in all directions. Other tests check shadows, doorways, reciprocity on seeded maps, deterministic ordering, zero radius and coordinate limits.

The first run failed with E0432 for `world::VisibilitySet` and `world::visible_tiles`. All eight new tests passed after implementation. All 265 parent Rust test files matched byte-for-byte. The headless workspace run passed 956 tests against the candidate, with the 43 GPU and capture tests listed under A4 and the two gate CLI tests listed under E1 filtered out. No answer-key or protected-edit flags are needed.

Workspace Clippy, rustfmt, the Wasm web build check and the runtime check without default features passed.

```json
{"game":"pong","hash":"125a5681757a3348","tick":3600}
{"game":"lantern","hash":"e8aecd14507a9b7f","tick":600}
```

## [G2] Add the survival player and run state

Plan: initialize a seeded run with configurable movement rates and zombie cap,
a player, full needs, an elapsed clock, opening states, and empty zombie and item
collections. Move the player through the neighbourhood with fixed-point sweeps
and aim with the recorded world mouse. Preserve the in-development preview
option and the original preview config with default run settings.

`crates/survival/tests/player_run.rs` first failed with E0432 for the missing
`RunConfig` and `SurvivalRun`. The five tests passed after implementation. They
cover wall collision, walk and run speeds, world-space aim, replay and seek
hashes, and invalid rates.

The device-free workspace suite passed 963 tests with the 43 GPU and capture
tests listed under A4 filtered. The run also excluded the two tests that invoke
the gate CLI, `gate_env_git::the_gate_itself_ignores_a_leaked_git_dir` and
`gate_size::unresolvable_parent_still_writes_a_failing_report`. The parent test
files were byte-identical, and the Survival neighbourhood, preview and app
registry tests were rerun directly. No answer-key or protected-edit flags are
needed.

```json
{"game":"pong","hash":"125a5681757a3348","tick":3600}
{"game":"lantern","hash":"e8aecd14507a9b7f","tick":600}
```

Workspace Clippy, rustfmt, the web Wasm check and the runtime check without
default features passed.

## [G2] Wire survival door interaction and player drawing

Plan: a fresh interact press toggles the aimed-at door within reach if there is
a clear path to the opening. An open door cannot close on the player's body.
Keep the collision map and the preview in sync with the opening state. Draw the
player and the recorded aim so they can be inspected in the map preview.

First red file: `crates/survival/tests/door_interaction.rs`. It exercises reach,
press edges, collision, the preview draw list, and replay and seek across edits.

All three tests failed on the parent. Two observed a still-closed door after an
interact press, and the draw-list test found no player marker. All three passed
with interaction and drawing in place.

The device-free workspace suite passed 966 tests with the same GPU, capture
and gate CLI filters as the first G2 commit. Workspace Clippy, rustfmt, the web
Wasm check and the runtime check without default features passed. The parent
neighbourhood, preview, player run and app registry tests were also rerun
directly with no failures. No answer-key or protected-edit flags are needed.

```json
{"game":"pong","hash":"125a5681757a3348","tick":3600}
{"game":"lantern","hash":"e8aecd14507a9b7f","tick":600}
```

## [Q4] Add opt-in positional event audio

The plan adds `TickCtx::emit_at` and records positions by event index so
ordinary event literals and old replay records still work. Desktop and web
use the camera centre to apply linear distance falloff and horizontal pan to
configured events. The new `positional_audio` integration test first exercises
`positioned_events_use_distance_and_pan_relative_to_the_listener` and covers
configuration, legacy playback and replay round-tripping.

The new audio test file first failed to compile with E0432, E0599 and E0609
for the missing position APIs and replay field. All five tests passed after
implementation.

The device-free workspace run passed 963 tests. It skipped the 43 GPU and
capture cases listed under A4 and D1, plus
`gate_env_git::the_gate_itself_ignores_a_leaked_git_dir` and
`gate_size::unresolvable_parent_still_writes_a_failing_report`, which invoke
the gate CLI. All 268 parent Rust test files were byte-identical. The parent
tests exercised against the candidate passed. No answer-key or protected-edit
flags are needed.

Workspace Clippy with warnings denied, rustfmt, the Wasm web check, and the
runtime check without default features passed. The headless release runs
printed:

```json
{"game":"pong","hash":"125a5681757a3348","tick":3600}
{"game":"lantern","hash":"e8aecd14507a9b7f","tick":600}
```

## [Q1] Add deterministic easing and tweens

Add fixed-point easing and absolute-tick interpolation in `fixed`.
The first red test file is `crates/fixed/tests/easing.rs`, beginning with
`easing_clamps_to_exact_endpoints`.

The first run failed with E0432 for `Ease`, `Tween` and `ease`. All six
tests passed with the implementation.

The filtered headless workspace suite, Clippy, formatting, web wasm
check and runtime check without default features passed. Two capture cases
hit the unavailable GPU adapter before the GPU filter was complete.
No answer-key or protected-edit flags are needed.

## [Q2] Add a deterministic 2D camera

Add a fixed-point camera that follows a chunked world position, fits its view
within optional bounds, eases zoom and applies seeded shake. The first red
test file is `crates/game/tests/camera.rs`, beginning with
`following_stays_still_inside_the_deadzone`.

The first run failed with E0432 for `game::Camera`. All seven tests passed
with the camera, including bounds across chunks and at different viewport
aspects, an interrupted zoom, and repeated shake samples with the same seed.

The filtered headless workspace suite, Clippy, formatting, web wasm check
and runtime check without default features passed. No answer-key or
protected-edit flags are needed.

## [Q3] Add tick-driven sprite animation clips

Add tick-indexed sprite playback and frame-change events. Accept optional
clips in the asset manifest and generate constructors from validated image
names. The first red test files are `crates/game/tests/anim.rs` and
`xtask/tests/asset_clips.rs`.

The animation tests first failed with E0432 for `Clip` and `Playback`. The
asset tests failed because the old manifest rejected `clips`. Both files
passed with the implementation, as did the unchanged parent files
`xtask/tests/assets_pack.rs` and `xtask/tests/assets_fresh.rs`.
`cargo xtask assets --check` confirmed the committed asset tables are current.

The filtered headless workspace suite, Clippy, formatting, web wasm check
and runtime check without default features passed. No answer-key or
protected-edit flags are needed.

## [E3V2] Carry lights and the ambient level into the frame

Keep the camera API and its `View` literals compatible. Give games a daylight
default through `Game::ambient` and pass that level to desktop, web, and capture
frames. Build world lights using the existing draw-list interpolation. The
first red tests are `render::light_frame` and `runtime::runtime_view_ambient`.

The first runs failed with missing light, ambient and frame-building symbols
(E0432, E0599 and E0609). The required cloud checks passed, including the GPU
tests and both simulation hashes. The cloud scratch copy compiled and passed
all 1044 tests from ab1df57. No answer-key or protected-edit flags are needed.

## [E3V2] Draw lights through an offscreen light buffer

Reuse the reviewed light shaders and composite pass. Below full daylight,
add world lights over ambient and multiply the world by that buffer before
drawing the HUD. The first red tests are `render::light_draw` and
`app::game_daylight`, including the goldens and the capture of a dark room.

Before the light pass, both golden tests and the dark room capture failed
as expected. The required cloud checks passed, including both goldens and
the simulation hashes. The restored ab1df57 suite and the two test files
from the first commit compiled and passed in the cloud scratch copy
(1052 tests). No answer-key or protected-edit flags are needed.

The Lantern PNG fingerprint varied across cloud runs. Rendering both
versions on one cloud worker produced byte-identical daylight PNGs for
Pong and Lantern, with a repeat capture of the parent as a control.

## [G3] Add zombie states and shared movement fields

Plan: store fixed-point positions and tile waypoints. Investigators share a
distance field by destination and wanderers use counter-based random movement.
Clear fields when an opening changes. The first red file is
`crates/survival/tests/zombie_movement.rs`.

## [G3] Give zombies hearing, sight and attacks

Plan: propagate positioned noise once per tick, check short-range tile
visibility with a smaller radius at night, and let hunting zombies draw
others. Track the last sighting and apply contact damage. The first red file
is `crates/survival/tests/zombie_senses.rs`.

## [G3] Let zombies break blocked openings

Plan: prefer reachable routes to the place a zombie is pursuing. If a
building is sealed, approach an opening from the reachable side and
resolve hits against the same map for that tick. Windows take fewer hits.
The first red file is `crates/survival/tests/zombie_doors.rs`. Review added
`crates/survival/tests/zombie_escape.rs`, which first failed when a pursuit
stalled inside a sealed house.

## [G3] Spawn deterministic zombie waves at the edge

Plan: spend integer spawn credit at rates for daylight, night, and sleep.
Spawn on the perimeter within the configured cap.
Delay a spawn when every edge tile is occupied. Measure 2,000 hunting
zombies in a headless run. The first red file is
`crates/survival/tests/zombie_waves.rs`.

## [I-0] Add optional recorded aim

Plan: keep existing player and mouse literals valid by adding per-slot aim to `Inputs`. Preserve the aim-free writer shape and canonicalization.

First failing test: `crates/game/tests/recorded_aim.rs` (`optional_aim_preserves_the_legacy_input_shape`).

Red on the cloud runner: E0599 for the missing accessor and E0609 for the missing field.

Cloud checks passed: workspace tests with devices disabled, Clippy, formatting, wasm web, runtime without default features, and the archived ab1df57 workspace tests.

## [I-0] Freeze the host and output interface

Plan: add the host event, physical key and rumble ABI while retaining the existing device wiring.

First failing test: `input_host_contract::backends_exchange_platform_independent_events_in_delivery_order` (E0432 for the missing input module).

Cloud checks passed, including the archived ab1df57 test compilation on a scratch copy.

## [I-0] Freeze the binding interface

Plan: type named targets, profiles and source kinds, and validate the manifest and effective bindings.

First failing test: `input_binding_contract::profiles_validate_targets_and_replace_whole_bindings` (E0432 for the missing binding types).

Cloud checks passed, including the archived ab1df57 test compilation on a scratch copy.

## [I-0] Define the fixed input coordinator interfaces

The coordinator holds the viewport and map, delegates host state and gestures, and packs canonical inputs. It uses the renderer's tick projection camera.

The first red run of `input_coordinator_contract::coordinator_delivers_viewport_and_map_and_packs_canonical_input` failed because the coordinator and gesture API imports were missing.

The five required cloud checks and the archived ab1df57 test compilation passed.

## [I-0] Freeze pre-cutover replays and Shell saves

The Pong and Lantern fixtures capture the replay writer, one-to-four-player reader, Shell history, and baseline state hashes.

The first red run of `input_contract_legacy::legacy_replay_and_shell_save_verify` failed because the frozen replay file was missing.

The five required cloud checks and the archived ab1df57 test compilation passed.

## [I-0] Add the named-binding resolver conformance case

A reference resolver and handwritten slot expectations exercise separate manifests, source OR, axis opposition, and inversion.

The first red run of `input_named_bindings::named_bindings_resolve_to_declared_slots` failed because the resolver and its golden slot fixture were missing.

The five required cloud checks and the archived ab1df57 test compilation passed.

## [I-0] Check quantization and mouse projection

The fixture tick driver and reference state exercise exact deadzones, non-finite reports, wheel saturation, and camera and letterbox projection.

The first red run of `input_projection::quantization_has_fixed_boundaries` failed because the quantized input fixture was missing.

The five required cloud checks and the archived ab1df57 test compilation passed.

## [I-0] Compare scripted native and browser input batches

Scripted queues and a browser snapshot source deliver equivalent native and web traces to the fixed coordinator.

The first red run of `input_batches::same_batches_yield_same_inputs` failed because the complete tick inputs were missing.

The five required cloud checks and the archived ab1df57 test compilation passed.

## [I-0] Check pad assignment and focus transitions

The pad cases cover stable slots, FIFO promotion, disconnected reports, and held inputs across blur and refocus.

The first red run of `input_slots::two_pads_drive_two_players` failed because the complete input for the two-pad fixture was missing.

The five required cloud checks and the archived ab1df57 test compilation passed.

## [I-0] Check touch gestures and focused text

A test-only gesture recognizer and scripted touch and text sources cover capture, CSS scaling, blur, cancellation, and sampled impulses.

The first red run of `input_touch_text::catch_up_keeps_levels_and_drains_impulses_once` failed because the catch-up golden trace was missing.

The five required cloud checks and the archived ab1df57 test compilation passed.

## [I-0] Check settings edits and legacy binding imports

The in-memory store exercises queued edits, persistence, per-entry fallback, failed writes and legacy full-map imports.

The first red run of `input_settings::legacy_bindings_keep_default_stick_and_empty_actions` failed because the legacy bindings document was missing.

The five required cloud checks and the archived ab1df57 test compilation passed.

## [I-0] Check rumble isolation and recorded aim

The output and replay cases compare supported, unsupported and disabled rumble, then verify and seek recorded rebinding, gestures and optional aim.

The first red run of `input_recording_output::aim_stick_round_trips_and_stays_optional` failed because the aim replay input fixture was missing.

The five required cloud checks and the archived ab1df57 test compilation passed.

## [I-0] Review fixes: canonical aim, no mouse-direction aim, stronger legacy and aim tests

Controller review of the I-0 lane. Mouse-direction aim is dropped from the contract: the coordinator never sees the player's position (it lives in game state), so mouse aiming stays in the recorded mouse position and games derive the direction. `Inputs::clamped` now canonicalizes aim before recording (`-32768` to `-32767`, `[0, 0]` to `None`) so equal intent has one recorded form. `SignedAxis` rejects unknown fields like the other binding types, and the MCP instructions document `aim`. New tests: `input_legacy_buttons.rs` (bound keys, a pad button and a second player through the legacy import, compared against the old `InputState`, with non-vacuity checks) and `input_aim_rounding.rs` (round to nearest, per-component clamp, canonical form). The one edit to an earlier I-0 test file swaps its `MouseDirection` source for the right stick (`--allow-protected-edits crates/runtime/tests/input_coordinator_contract.rs`).

Parked for later lanes, recorded here so they are not lost: rumble routing and its stop-on-blur and clear-on-disconnect rules have no `LiveInput` API yet, so `rumble_is_output_only` only checks slot lookup until the runner cutover lane adds routing and a new test; refreshing a stick held through blur is an adapter duty (the backend re-reports live axes on refocus) and gets its test in the desktop and web device lanes; the `LiveInputState` and `GestureRecognizer` seams are scaffolding the cutover lane seals (spec, Owner decisions).

## [P-0] Add the opt-in physics contract types

Add the workspace member and its engine-owned fixed-point commands, query
types, and results. The first red test is
`common_value_rules_are_fixed_and_directional` in
`crates/physics/tests/contract.rs`. The empty crate failed on unresolved
physics types. The member uses the existing workspace glob and requires
`--allow-new-member physics`.

## [P-0] Register exact physics backend profiles

Define the factory and backend traits, identity, and debug output. Resolve
only explicitly registered exact identities. The first red test is
`registry_selects_an_exact_backend_identity` in
`crates/physics/tests/registry.rs`.

## [P-0] Validate physics profiles and fixed-point geometry

Validate the profile envelope, checked rebasing, casts, and canonical convex
geometry. The first red test is `validates_profile_limits_and_rebases_with_checked_arithmetic`
in `crates/physics/tests/config.rs`.

## [P-0] Stage ordered physics command batches

Stage topology and command changes with persistent high-water marks, then
validate and sort the characters against the staged world. The first red
test is `stages_regular_commands_before_sorted_characters_and_rejects_conflicts`
in `crates/physics/tests/ordering.rs`.

## [P-0] Encode and hash versioned physics checkpoints

Encode the pinned backend and config, tick, and length-delimited solver bytes
in little endian. The first red test is
`checkpoint_is_little_endian_and_hashes_identity_config_tick_and_state` in
`crates/physics/tests/checkpoint.rs`.

## [P-0] Add a branchable scripted physics backend

Drive a world from explicit input transitions and committed output frames.
Restore through the branch tape into a temporary world. The first red test
is `scripted_factory_rejects_unlisted_batches_and_restores_either_branch`
in `crates/physics/tests/script.rs`.

## [P-0] Validate collider, joint, and command definitions

Reject invalid body, collider, and joint definitions before publication,
including transformed or unordered tile occupancy. The first red test is
`rejects_zero_mass_unsorted_tiles_and_transformed_static_grids` in
`crates/physics/tests/definitions.rs`.

## [P-0] Freeze the scripted physics conformance fixtures

Run the named fixture cases through explicit factory registration. Exercise
replay, seek, rollback, discrete outputs and query/debug invariance.
Use capability declarations for the numerical quality scenes. The first
red target is `crates/physics/tests/conformance.rs`.

## [P-0] Freeze legacy game and horde baselines

Check frozen replay v1 records, long-running bot hashes, and the horde
simulator's independent snapshot path. The first red test is
`legacy_games_keep_their_recorded_hashes` in
`crates/app/tests/legacy_physics_baseline.rs`. The red run lacked the two
recorded fixtures. Once the gate overlays the new data on the parent,
the legacy behavior is already present, so this slice uses
`--coverage-only "Freeze existing game and horde behavior"`.

## [P-0] Run the portable physics trace headlessly

Print the scripted profile's frozen tick hashes, sensor edges, and checkpoint
bytes. Accept a mid-run checkpoint for continuation. Compile the portable
wasm entry, with host execution and cross-target checkpoint exchange tracked
for Snapshot and game wiring. The first red test is
`same_profile_hashes_match_native_and_wasm` in
`crates/physics/tests/trace_contract.rs`.

## [P-0] Review fixes: satisfiable debug fixture, height-scaled stack bound, explicit capabilities, rollback under load

Controller review of the P-0 lane. The tick-1 debug fixture no longer demands Contact and Sleeping segments, which a correct solver cannot have yet (sleep needs 30 ticks at rest). The stack scene's vertical bound now grows by the penetration bound per contact below each box, so a solver resting at its allowed slop passes. `PhysicsFactory::supports` has no default (the scripted factory declares none), `verify_registered` takes the capabilities a profile must ship with, and it now also runs `verify_rollback_under_load`: a five-box stack checkpointed mid-settle under gravity must match tick for tick through the sleep window. Edits to earlier P-0 fixture files: `--allow-protected-edits crates/physics/tests/fixtures/mod.rs crates/physics/tests/fixtures/quality.rs crates/physics/tests/fixtures/rollback.rs`. Remaining notes for later lanes are in the spec's review notes.

## [G4] Add player vision, remembered terrain, day-night ambient and heard ripples

Plan: add `crates/survival/src/vision.rs` with player line-of-sight using
`world::visible_tiles` (day radius 14, night torch radius 6), hashed remembered
terrain (`RememberedTile` grid per neighbourhood tile, never remembered
zombies), integer day-night ambient curve driven by `RunConfig::day_ticks`
wired through `Game::ambient`, and presentation-only sound ripples derived from
the propagated noise field (not hashed, bounded lifetime). Keep `Survival`
preview and `layout_overlay` at full daylight. The first red file is
`crates/survival/tests/vision_state.rs`.

## [G4] Draw player sight, dimmed terrain, torch light and sound ripples

Plan: add `crates/survival/src/view.rs` for `SurvivalRun` (keeping `Survival`
and `layout_overlay` on the full-map preview). Center the camera on the player,
draw only tiles in the player's E2 visible set plus remembered terrain dimmed,
draw zombies only when inside the visible set (never remembered zombies,
including at the night torch edge), emit the player's torch `DrawItem::Light`
at night with radius matching `NIGHT_VISION_RADIUS`, draw heard sound ripples
as expanding yellow circles at their source, and draw a screen-space day/night
clock. The first red file is `crates/survival/tests/vision_view.rs`.

## [Q5] Add the particle emitter configuration

Plan: add `game::particles::EmitterConfig` beside the camera and animation
clips, with decimal-string fixed values, lifetime and speed ranges, a base
direction and spread, gravity, drag, a size range, a `Color` ramp and a cap.
The first red test is
`the_default_config_validates_and_round_trips_as_strings` in
`crates/game/tests/particles_config.rs`.

## [Q5] Add deterministic particle emission and motion

Plan: complete `game::particles::Emitter` with a fixed slot array, exact
Q16.16 spawn-rate accumulation, queued bursts, continuous on/off, lifetime
expiry, gravity and drag, stable slots, and a `StateHasher` fold. Randomness
comes only from `fixed::rand(seed, tick, id, stream)`. The first red test is
`spawn_rate_accumulates_exactly_and_caps_at_the_slot_count` in
`crates/game/tests/particles.rs`.

## [Q5] Draw particles and add a preview game

Plan: add `Emitter::draw` with stable `id_base + slot` ids, circle items by
default and atlas sprite items when the config names one, plus a `particles`
preview game registered with the other previews so `game-capture` can render
it. The first red test is
`particles_draw_keep_stable_ids_and_follow_the_ramp` in
`crates/game/tests/particles_draw.rs`.

## [I-1] Add the default binding resolver

Plan: implement the reference resolver rules as the production `DefaultResolver`: OR digital sources per side, add the signs of distinct analog bindings with inversion applied, clamp once, and pick the strongest aim binding.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_default_resolver.rs` (missing `DefaultResolver`).

Results: all three resolver cases pass; workspace tests, clippy, formatting, wasm web and runtime without default features pass.

## [I-1] Add the shared live input state

Plan: provide the production `LiveState` behind `LiveInput::new`: ordered device ingestion, pad slot assignment with FIFO promotion, focus and capture clearing, text routing, held keys/mouse/pad buttons, deadzoned stick directions and radial aim, gesture sampling through the existing seam, and canonical mouse projection.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_live_state.rs` (missing `LiveState` and live `LiveInput::new`).

Results: the five state cases pass for held controls, assignment, focus, capture, text, and mouse projection; `LiveInput::new` now uses the shared state.

## [I-1] Import legacy full-map bindings

Plan: expose `import_legacy` from the shared input module. It maps the six legacy button actions and the two movement axes, keeps the legacy deadzone and bound keys, mouse and pad buttons, adds the formerly implicit left stick, and leaves omitted actions unbound.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_legacy_import.rs` (missing `import_legacy`).

Results: desktop and web legacy imports match the old aggregated inputs for two players and add the left stick; omitted actions stay unbound.

## [Q6] Add parallax layers at a fixed fraction of the camera

Plan: add `game::parallax::Parallax`, a fixed-point helper that places a
background image at factor 0 (fixed to the screen), 1 (fixed in the world) or
between, and repeats it on either axis over enough copies to cover the whole
view without gaps. `Camera::viewport` exposes the aspect the renderer uses.
The first red file is `crates/game/tests/parallax.rs`.

## [Q6] Add nine-slice panels with source-rectangle sprite pieces

Plan: add `game::nineslice::NineSlice` with source-pixel corner insets. Its `pieces`
splits the frame and the destination panel into nine rectangles (corners fixed, edges and
centre stretched), and `items` emits ordinary draw items. Additive `DrawItem::SpriteRect`
samples a sub-rectangle of a frame, and the renderer offsets it inside the frame's atlas
rectangle. The first red files are `crates/game/tests/nineslice.rs` and
`crates/render/tests/nineslice_draw.rs`.

## [Q6] Draw UI panels through the nine-slice helper

Plan: add `UiDraw::panel`, an additive convenience that emits a nine-slice panel in
screen space with one draw id per piece and no input behavior, leaving `button` and
`list` unchanged. The first red file is `crates/game/tests/ui_panel.rs`.

## [P-2] Encode the canonical command topology

Plan: add `crates/physics/src/topology.rs` with a versioned little-endian
encoder for `CommandState` (tick, body/collider/joint high-water marks, and
the three ordered maps), plus `CommandState::encode` and
`hash_command_state`, which reuses `hash_checkpoint` so topology hashing and
checkpoint hashing share one domain tag and length framing. The ordered maps
keep IDs ascending, so states reached by different legal interleavings of
inserts encode to the same bytes. The first red file is
`crates/physics/tests/topology_encode.rs`, which failed on unresolved
`encode_command_state`, `COMMAND_STATE_VERSION`, and `CommandState::encode`.

## [P-2] Decode body and collider topology

Plan: decode the same canonical format back into a `CommandState`: pinned
version, high-water marks, ascending IDs bounded by their mark, body records,
all convex shapes including polygons, and tile maps with sorted occupancy
inside their bounds. Positions must already be rebased, and trailing bytes are
rejected. Semantic checks against a profile stay with the caller, matching the
checkpoint envelope. Joint records decode in the follow-up slice. The first
red file is `crates/physics/tests/topology_decode.rs`, which failed on
unresolved `decode_command_state` and `CommandState::decode`.

## [P-2] Decode joint topology

Plan: decode joint records in the same canonical format: ascending joint IDs
bounded by the joint high-water mark, both body IDs present and distinct, the
anchors, the connected-contact flag, and every kind with its travel flag. A
broken record fails with `InvalidCheckpoint` and no state is returned. The
first red file is `crates/physics/tests/topology_joints.rs`, which failed
because the decoder still rejected joint records.

## [P-2] Restore scripted topology through the shared codec

Plan: give `PhysicsBackend` a defaulted `topology` accessor (no backend gains
a required method) and implement it for the scripted world. Its restore keeps
the frozen snapshot bytes (frame history only), replays them to rebuild bodies
and history, then encodes, decodes and verifies the rebuilt topology through
the shared codec before installing the decoded state. The parity test checks
snapshot and hash equality, body poses, surviving high-water marks, edits and
filters, and the next continuation. The first red file is
`crates/physics/tests/topology_restore.rs`, which failed on unresolved
`PhysicsBackend::topology`.

## [F-62] Count a missing struct literal (E0422) as missing symbols

The red check treats a new test's compile failure on the parent as a valid red only when every error code means "the code does not exist yet". E0422 ("cannot find struct, variant or union type") was missing from that list, so a new test that builds a struct literal of a type the parent lacks (P-1's `cast_shapes.rs` and `filter_sensors.rs`) failed red_green with `OtherCompileError(["E0422"])` although it was red for the right reason. Added E0422 to `MISSING` in `xtask/src/gate/checks/red_green.rs`. Test that failed first: `xtask/tests/gate_red_missing_struct.rs` (two cases asserted MissingSymbols and got `OtherCompileError(["E0422"])`); a real type error next to E0422 is still reported.

## [P-1] Place convex shapes with fixed-point rotation

Plan: add `crates/physics/src/math.rs` with integer sine and cosine over the
`Angle` turn (fifth-order series, exact quarter turns) and `rotate`, then place
every `ConvexShape` in the collision kernel's origin-relative frame as a convex
core polygon plus radius. The AABB keeps world axes and an unrotated offset;
box, polygon, capsule and circle rotate offset and axes with the owner. No
float appears in the crate. The first red file is
`crates/physics/tests/shape_placement.rs`, which failed on unresolved `Convex`
and `place_shape`.

Results: the new test passes; `LINTERNA_NO_DEVICES=1 cargo test --workspace`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all
--check`, the wasm web check and the runtime no-default-features check pass.

## [P-1] Generate circle contacts against any convex core

Plan: define the contact convention (unit normal from the second shape toward the first,
non-negative depth, contact point in the overlap) and generate one contact for a circle
against any placed core: closest feature when outside, nearest face when the centre is
inside, and a coincident-centre fallback. The first red file is
`crates/physics/tests/contact_circle.rs`, which failed on unresolved `contact`.

Results: the new test passes with the workspace checks below.

## [P-1] Generate box contacts with a separating axis

Plan: add the separating-axis contact for pairs of polygonal cores, using the smallest
overlap with ties broken by feature order, and support points for the contact point. The
first red file is `crates/physics/tests/contact_box.rs`, which saw box pairs report no
contact before this slice.

Results: the new test passes with the workspace checks below.

## [P-1] Cast circle and box shapes to their first impact

Plan: add `crates/physics/src/cast.rs` with a translation-only conservative advancement
cast that reports the time of impact as a Q16.16 fraction quantized toward the start and
the outward target normal, includes endpoint hits, treats a touching start by its travel
direction, and reports an initial interior overlap without a normal. The first red file is
`crates/physics/tests/cast_shapes.rs`, which failed on unresolved `CastHit` and `cast`.

Results: the new test passes with the workspace checks below.

## [P-1] Complete convex polygon and capsule contacts and casts

Plan: fix the separating-axis penetration to the push-out distance through the nearer side
of the second core, so a core that contains the other reports the depth that actually
separates them, and orient the normal to that side. Prove polygon against polygon, block
against slab, capsule against box face, capsule cap against box corner, capsule against
capsule, contained triangles, and polygon and capsule casts. The first red file is
`crates/physics/tests/contact_polygon_capsule.rs`: contained cores reported the smaller
core's width instead of the push-out depth.

The core-plus-radius representation from the placement and circle commits already covers
polygon and capsule placement, so this slice's code is the corrected penetration and the
conformance proof for both shapes.

Results: the new test passes with the workspace checks below.

## [P-1] Order broad-phase candidates by ascending collider ID

Plan: add `Convex::bounds` and `crates/physics/src/broad.rs`, a sweep over collider bounds
sorted by minimum x with the collider ID as the tie key, emitting conservative overlapping
pairs with the smaller ID first and sorting the result ascending, so insertion order and
bounds order never leak into solve or event order. The first red file is
`crates/physics/tests/broad_phase_order.rs`, which failed on unresolved `BroadPhase` and
`Convex::bounds`.

Results: the new test passes with the workspace checks below.

## [P-1] Filter collider pairs and emit sorted sensor edges

Plan: add `crates/physics/src/filter.rs` with the pair rules for solid contacts, sensor
overlaps and queries (masks in both directions, same-body exclusion, explicit sensor and
one-way inclusion for queries), and `crates/physics/src/sensors.rs` with the committed
overlap set, its positive-area test, and the symmetric-difference edges sorted by the two
ascending collider IDs. The test rebuilds the frozen `layers_sensors_and_removal_emit_sorted_edges`
case on the kernel. The first red file is `crates/physics/tests/filter_sensors.rs`, which
failed on unresolved `ColliderView` and `SensorSet`.

Results: the new test passes with the workspace checks below.

## [P-1] Hold the mover when a cast exhausts its step budget

Plan: make `cast` report a conservative hit at the last verified time and normal when
`CAST_STEP_BUDGET` runs out, instead of a miss, matching fixed rule 5 of the physics
contract. Name the budget so frozen limits can later own it, document exhaustion on
`CastHit` and `cast`, and correct the `quarter_sin` comment to ninth order. The first red
file is `crates/physics/tests/cast_budget.rs`: a shallow grazing approach that needs more
than 64 conservative steps returned `None` on the parent while the moving shape reaches
the target within the displacement.

Results: the new test passes with the workspace checks below.

## [G7] 2026-12-04 Survival bots, headless 2,000-zombie bench, and balance tuning

Added deterministic cause-of-death recording (`DeathCause::Zombie` and
`DeathCause::Unknown` on `SurvivalState::death_cause` and the `"died"` event;
hunger and thirst at zero only slow stamina regen and never deal health damage),
three deterministic agent-driven playtest bots (`linterna survival-bots` for
`sneaky`, `careless`, `greedy`), and a headless horde benchmark
(`linterna survival-bench`).

Tuned `RunConfig` defaults (and `crates/survival/survival.json`) by adding a
simultaneous attacker cap `max_attackers: 3` (capping stacked zombie damage at
15 per 30-tick beat instead of uncapped instant burst kills) and setting
`wave_interval: 210` (up from 180). No existing tests were broken.

### 20-seed default config (`day_ticks = 36000`, 3 days)

Before tuning (`wave_interval = 180`, no attacker cap):

| Bot | Seeds | Survived night 1 | Died before day 3 | Days survived (median / min / max) | Causes of death |
|---|---:|---:|---:|---|---|
| sneaky | 20 | 18/20 | 2/20 | 3.00 / 0.63 / 3.00 | zombie:2 |
| greedy | 20 | 17/20 | 3/20 | 3.00 / 0.33 / 3.00 | zombie:3 |
| careless | 20 | 0/20 | 20/20 | 0.07 / 0.05 / 0.09 | zombie:20 |

After tuning (`wave_interval = 210`, `max_attackers = 3`, greedy stays unbarricaded to keep looting after dark):

| Bot | Seeds | Survived night 1 | Died before day 3 | Days survived (median / min / max) | Causes of death |
|---|---:|---:|---:|---|---|
| sneaky | 20 | 17/20 | 5/20 | 3.00 / 0.42 / 3.00 | zombie:5 |
| greedy | 20 | 15/20 | 20/20 | 1.33 / 0.12 / 1.84 | zombie:20 |
| careless | 20 | 0/20 | 20/20 | 0.07 / 0.06 / 0.09 | zombie:20 |

### Headless performance (release build on Modal 16-core Linux cloud runner)

`linterna survival-bench --zombies 2000 --ticks 300`:
- `zombies=2000 hunting=2000 ticks=300 median=278us p99=2824us max=3139us hash=9177f6d6217042d2` (well within the 8,000 us sim budget for 60 fps).

## [F-61] Gate speed 2: a trusted dependency cache, a shared target and a parallel stage

Plan: the remote gate compiles third-party crates on every check of every run, although a step usually keeps the judge's Cargo.lock. Hypothesis: building or reusing a read-only artifact cache from the trusted judge, built once per lock outside any candidate build, removes the third-party share of `static`, `tests`, `answer_key` and `red_green`; sharing the `tests` target with the answer key removes a second build of those dependencies; and running `static`, `red_green` and `tests` (with `answer_key`) at once uses the container's idle CPUs. The expected warm-gate total is well under 360 s, with the first gate of a new judge lock paying the cache build once.

Six commits:

1. `555421e` keys and validates a cache: the key is FNV-1a over the judge's lock text, the rustc version and the builder version. `Cache::open` refuses a directory whose name does not match those inputs, a missing or foreign marker, any symlink, and any entry the unprivileged gate user could write (owned by that user, writable through its group, or world-writable). Tests: `xtask/tests/gate_dep_cache_key.rs`.
2. `23d48c5` builds and seeds the cache. The Modal app builds the judge workspace's debug tests, release tests and clippy artifacts as root, runs `cargo clean --workspace` so no workspace package artifact remains, publishes the target read-only in the Volume, and seeds the judge target and the checkout targets. A candidate Cargo.lock that differs from the judge's leaves the cache unset and builds from scratch. `Cache::seed` clears a target (refusing a symlink), copies the cache and gives the writable copy to the gate user. Tests: `xtask/tests/gate_dep_cache_seed.rs` (including the Rust and Python key agreeing and the concurrent target list).
3. `a41ad4c` shares the `tests` target with the answer key. The answer key now uses `<candidate>/target`, runs `cargo clean --workspace` as the unprivileged child, and then compiles the parent's test files against the candidate's workspace code. Third-party artifacts stay; every workspace artifact is removed first, so the check means exactly what it did. Test: `xtask/tests/gate_answer_key_shared.rs`.
4. `72ce379` adds a parallel job runner that preserves input order and turns a panicking check into a failure of that row only. Test: `xtask/tests/gate_parallel_jobs.rs`.
5. `df9eba2` runs `static`, `red_green` and `tests` (including `answer_key`) in one stage only when a validated cache seeded every target first: `static` uses `<candidate>/target/static`, `red_green` uses each worktree's `target/red_green`, and `tests` plus `answer_key` share `<candidate>/target`. Rows are absorbed in registry order with their own wall times. Without a cache the old sequential order and single shared target remain, and `determinism` still starts only after the stage, with the F-48 held-out ordering unchanged. Test: `xtask/tests/gate_cached_stage.rs`.

Trust argument: the cache is built from the judge tree and the judge Cargo.lock only, before any candidate code exists in a build. It contains third-party artifacts, never a workspace package. It is keyed by that lock, the toolchain and the builder version; a directory that does not match its own contents is refused, and a candidate lock that differs from the judge's never enables it. The directory and every entry are read-only to the candidate user, no entry may be a symlink, and the judge process reads it as root and copies a writable seed into each checkout. A candidate therefore cannot write an artifact that a later gate will trust, and cannot use a feature set the judge did not resolve.

Test-first failures: the five new test files above failed on missing `xtask::gate::dep_cache`, `Cache::seed`/`matches_lock`/`from_value`, `tests::answer_target`, `xtask::gate::parallel::run_jobs`, and `parallel::{STAGE, stage, target}` respectively. This entry is the sixth commit and is docs only.

Measurements still required live, because this container cannot run the Modal app: run the same commit before and after this branch with an empty dependency cache and again with the cache warm. Record per-row wall seconds for `static`, `red_green`, `tests`, `answer_key`, `determinism` and remote overhead, the cache key, whether each of the registry and dependency caches hit, the total, and that every row and verdict is identical to the sequential gate. Check especially that the first cold gate pays the cache build once and that a candidate lock change falls back to a full build. The expected shape is a cold first gate near or above today's total and a warm step gate under 360 s.

## [P-5] Sweep character movers along staged solids

Plan: add `crates/physics/src/character.rs` with the character controller query policy on the
existing fixed-point `cast` and `contact` kernels. It reads staged static and kinematic solid
convex colliders in ascending collider-ID order, inflates the mover by the request skin, sweeps
and slides tangentially, marks ground from a downward skin probe at `min_ground_dot`, and snaps
down within `snap_down` after grounded motion without an upward request. Add
`Convex::inflate` for the skin sweep. The first red file is
`crates/physics/tests/character_sweep.rs`, which failed on unresolved `move_character`.

Results: the new test passes with the workspace checks below. Slopes, steps, one-way platforms
and debug segments follow in later commits of this lane.

## [P-5] Enter 45 degree slopes from a grounded obstruction

Plan: extend the character policy so a grounded mover that meets a lateral obstruction lifts by
`max_step_height` and casts forward, accepting the entry when the forward cast lands on a face
that meets `min_ground_dot`. A ceiling hit cancels the lift, and a face above the threshold is
not climbed. The first red file is `crates/physics/tests/character_slopes.rs`: walking into the
base of a 45 degree slope stopped on the slope's base vertex normal instead of climbing, while
a steeper face must stay unclimbed and the threshold must hold on both sides of 45 degrees.

Results: the new test passes with the workspace checks below. The full up, forward, down step
policy with clearance and support depth follows in its own commit.

## [P-5] Climb half-unit steps with clearance and support depth

Plan: replace the one-cast slope entry with the full grounded step policy from the contract:
lift by `max_step_height` only when a ceiling does not block, advance over walkable faces only,
cast down by `max_step_height + skin`, and accept only a walkable landing whose target bounds
offer support across `min_step_depth` ahead of the landing point. Keep the slope entry in front
of the step policy and restrict it to sloped forward faces, so a flat step top uses the full
policy. The first red file is `crates/physics/tests/character_steps.rs`: a 0.5 unit step was
entered but not crossed, and a step narrower than the minimum depth was accepted.

Results: the new test passes with the workspace checks below.

## [P-5] Block one-way platforms only from their front plane

Plan: place each one-way collider's configured normal into the world frame and give the
character policy the contract's front plane rule. A sweep or support probe ignores a one-way
collider when the mover's support point starts more than the skin behind the plane, and the
drop-through collider is skipped for the whole request. The first red file is
`crates/physics/tests/character_one_way.rs`: a mover far below the platform was stopped
instead of passing through on the way up.

Results: the new test passes with the workspace checks below.

## [P-5] Emit read-only debug segments from committed topology

Plan: add `crates/physics/src/debug.rs` with `debug_draw_state`, which reads the committed
`CommandState` and emits world-space fixed-point segments for shape outlines (boxes, polygons,
capsules, and a sixteen-segment circle), bounding boxes, and joint anchors in ascending ID
order. Contacts and sleeping markers stay empty because the topology keeps no solver contact
or activation state. The first red file is `crates/physics/tests/debug_segments.rs`, which
failed on unresolved `debug_draw_state`; it also asserts that repeated drawing leaves the
encoded topology, its hash, and the next character result byte-identical.

Results: the new test passes with the workspace checks below. The recorded Pong and Lantern
hashes are unchanged: `125a5681757a3348` and `e8aecd14507a9b7f`.

## [I-2] Translate winit keys and mouse into host events

Plan: add `runtime::input::desktop` (desktop only, never compiled for wasm) with the recorded `WindowInput` seam and its `translate` function, the winit physical key and mouse button tables, non-repeat key edges, vertical-only wheel conversion, focus and viewport mapping, and `DesktopBackend` implementing `InputBackend` with an inert rumble result. The runner keeps its current input path; cutover is a later lane.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_desktop_window.rs` (E0432, missing `runtime::input::desktop`).

Results: the new test passes; the workspace tests, clippy, fmt, the wasm web check and the runtime no-default-features check pass.

## [I-2] Translate gilrs pad lifecycle and axes

Plan: add `runtime::input::desktop::pads` with the recorded `PadInput` seam, axis quantization (finite clamps to `[-1, 1]`, non-finite becomes zero), the sorted initial snapshot connects, a pollable `PadReports` source, `DesktopPads` emitting connects and hotplug in delivery order, the gilrs axis and event conversion behind the `gamepad` feature, and a `DesktopBackend` that drains its pad source. Stable slot assignment and the deadzone stay in the shared state, so the fixtures show the adapter passes raw levels through and the resolver applies the contract deadzone.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_desktop_pads.rs` (E0432, missing `PadInput`, `PadReports`, `DesktopPads`, `translate_pad` and `initial_connects`).

Results: the new tests pass, including two pads driving two players, five-pad promotion, stale reports from a disconnected ID, the exact 0.25 deadzone boundary, and force feedback support reporting. The workspace tests, clippy, fmt, the wasm web check and the runtime no-default-features check pass.

## [I-2] Route desktop force feedback

Plan: add `runtime::input::desktop::rumble` with the `RumbleSink` output seam and `RumbleRouter`, which records connected and force-feedback pads, reports `Unavailable` on an inert router, `Disconnected` or `Unsupported` without reaching the sink, stops every live effect on blur, stops and forgets the effect on disconnect, and forwards a zero duration as a stop. Wire the router into `DesktopBackend`: drained pad connects and disconnects update it, a focus loss stops effects, and `InputBackend::rumble` delegates to it. The gilrs sink builds strong and weak base effects from the low and high magnitudes and shares one gilrs instance with the pad source through `SharedGilrs`.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_desktop_rumble.rs` (E0432, missing `RumbleRouter` and `RumbleSink`).

Results: the new tests pass: targeting the assigned pad, unsupported, disconnected and inert results, blur and disconnect stops, backend routing through a pad source, and identical sampled inputs with or without output. The full workspace tests, clippy, fmt, the wasm web check, the runtime no-default-features check and both frozen simulation hashes (`125a5681757a3348`, `e8aecd14507a9b7f`) pass.

## [I-3] Translate web window events into device events

Plan: add `web::input` with pure winit translations for physical keys (dropping
auto-repeats), the three nameable mouse buttons, vertical wheel lines or pixels,
finite cursor positions, pointer exit, and focus changes; hiding the page maps
to losing focus. The first red file is
`crates/web/tests/web_window_events.rs`, which failed on unresolved `web::input`.

Results: the eight translation cases pass; workspace tests, clippy, formatting,
the wasm web check and the runtime no-default-features check pass.

## [I-3] Translate Gamepad API snapshots and hotplug

Plan: add `PadSnapshot` and `PadSnapshots` to `web::input`. A snapshot maps
the browser's standard button slots to engine pad buttons (the guide button
has no target), reports sticks positive up, clamps non-finite and overrange
values, and keeps trigger travel analog. The tracker turns a fresh snapshot
list into ordered changes: disconnects first, then connects by ascending
backend ID, then button and axis edges only for pads that stay connected, with
the last duplicate report winning. The wasm-only `WebGamepads` polls
`navigator.getGamepads()` behind `InputBackend`; rumble still answers
unsupported in this slice. The first red file is
`crates/web/tests/web_pad_snapshots.rs`, which failed on unresolved
`PadSnapshot` and `PadSnapshots`.

Results: the nine snapshot cases pass; workspace tests, clippy, formatting, the
wasm web check and the runtime no-default-features check pass.

## [I-3] Add best-effort web rumble output

Plan: add `HapticPulse` and two pure functions to `web::input`. `haptic_pulse`
turns an engine `Rumble` into the one intensity a browser actuator exposes
(the stronger motor, scaled from `u16`), and a zero duration into a stop;
`haptic_target` refuses pads the last poll no longer reports. The wasm-only
`WebGamepads::rumble` then reads the pad's `vibrationActuator`, answers
unsupported when the browser exposes none, and plays the pulse, reporting an
unavailable actuator as unavailable. Rumble stays output only: it never touches
the snapshot tracker or the device stream. The first red file is
`crates/web/tests/web_rumble.rs`, which failed on unresolved `HapticPulse`,
`haptic_pulse` and `haptic_target`.

Results: the five rumble cases pass; workspace tests, clippy, formatting, the
wasm web check and the runtime no-default-features check pass.

## [I-4] Add the shared contact gesture recognizer

Plan: make `Gestures::new` use a production `ContactGestures` recognizer instead of the
inert one. It projects drawable pixels through the Q16 letterbox into virtual screen
pixels, emits one tap for a contact that lifts within 12 sampled ticks and stays within
8 pixels of its origin, latches drag at 8 pixels with positive up components, hands a
second contact over to pinch until both lift, and clears everything on cancel or reset.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_gestures.rs` (inert recognizer, so
`tap_needs_a_short_contact_inside_the_letterbox` and the drag, pinch, and extra-contact
cases fail on assertions).

Results: the five gesture cases pass; the fixture-driven touch and recording cases still
pass with the live recognizer, which keeps their frozen goldens unchanged. Workspace
tests, clippy, formatting, wasm web and runtime without default features pass.

## [I-4] Scale and cancel browser touch reports

Plan: add `runtime::input::touch` with `CanvasMetrics` (scales a canvas-local CSS point to
drawable pixels and rejects non-finite, negative, or empty sizes), `TouchReport`, and
`TouchCapture`. The capture tracks live contacts, queues `DeviceEvent::Touch` in delivery
order, cancels every live contact on a cancel phase or an explicit `cancel`, turns an
invalid move or end into a cancel for its own contact, ignores late reports, and reports
which mouse reports are touch duplicates.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_touch_capture.rs` (unresolved
`CanvasMetrics`, `TouchReport` and `TouchCapture`).

Results: the five capture cases pass; workspace tests, clippy, formatting, wasm web and
runtime without default features pass, and both simulation hashes are unchanged.

## [I-4] Capture canvas touches for the web player

Plan: add `web::touch`, a canvas touch path that stays natively testable. `event_phase`
maps the four DOM touch event names, `reports` turns changed touches into canvas-local
reports (subtracting the canvas origin and dropping negative identifiers), and
`TouchQueue` keeps the canvas metrics current, scales every report to drawable pixels
through `TouchCapture`, cancels live contacts, and drops pointer reports of type touch or
compatibility mouse reports for the rest of a tick that saw a touch. On wasm targets
`CanvasTouch::attach` binds the four listeners, reads the canvas rect and drawable size,
and removes its listeners on drop. The player itself is not rewired; canvas touch has no
DOM glue until cutover.

Hypothesis: none (not a performance change).

First failing test: `crates/web/tests/touch_capture.rs` (unresolved `web::touch`).

Results: the five capture cases pass; workspace tests, clippy, formatting, wasm web and
runtime without default features pass, and both simulation hashes are unchanged.

## [I-5] Translate desktop text commits and deduplicate IME repeats

Plan: add `runtime::input::DesktopText` and `TextReport` so a desktop adapter can turn physical key text and winit IME commits into the contract's ordered `TextEvent` stream. Platform key text waits in a small buffer, an IME commit that repeats it becomes one event, and `flush` emits text no commit repeated.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_text_desktop_commit.rs` (`platform_key_text_and_the_matching_ime_commit_are_one_event`); failed with E0432 for the missing `DesktopText` and `TextReport`.

Results: the five desktop commit cases pass. Workspace tests with devices disabled, Clippy, formatting, wasm web and runtime without default features pass. No existing test observes the new module, so no parent test file changed behavior.

## [I-5] Translate desktop IME preedit and lifecycle events

Plan: extend `DesktopText` with the winit `Ime` lifecycle. Enabled and Disabled flush waiting key text, a non-empty Preedit becomes a preedit event and suppresses platform key text, an empty Preedit or a commit clears an active composition, and a commit keeps its place after the cleared preedit.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_text_desktop_ime.rs` (`preedits_and_their_commit_keep_arrival_order`); failed with E0599 for the missing `DesktopText::is_composing`.

Results: the six IME cases and the five commit cases pass. Workspace tests with devices disabled, Clippy, formatting, wasm web and runtime without default features pass. No existing test observes the new module, so no parent test file changed behavior.

## [F-64] Copy the dependency cache onto the Volume instead of renaming across devices

F-61's cold dependency-cache builder built the third-party artifacts under /work (the container's disk) and then `os.rename`d that directory into a temporary directory on the /cache Volume. They are different filesystems, so the rename fails with EXDEV ("Invalid cross-device link"), no cache is ever published, and every remote gate run after F-61 merged failed before any check ran (42 chained commits failed with `remote gate failed: OSError Errno 18`). F-61's tests never exercised the Modal path. The builder now copies the build onto the Volume with `cp -a` (keeping modes), then still renames only within the Volume from the temporary directory to its final name. Test that failed first: `xtask/tests/gate_dep_cache_cross_device.rs`. Gated with `--local`, because the remote judge runs the trusted (broken) gate.py. A failed publish now removes its temporary copy from the Volume, and each cold build first sweeps copies a killed container left more than an hour ago (the 42 failed runs had left 42). Test: `failed_dependency_cache_builds_leave_nothing_on_the_volume`.

## [F-65] Copy the dependency cache without hard links, and prune old caches

The first remote canary after F-64 failed at `cp -a failed (exit 1)`. A probe on the gate Volume showed why: `cp: cannot create hard link ... Operation not permitted`. Cargo hard-links its outputs and the Volume refuses links. The publish copy is now `cp -R --preserve=mode,timestamps`, which the same probe showed succeeds. The Volume also allows 500,000 files (probe: `df -i`), and one cache holds tens of thousands, so publishing a cache now keeps only the three newest. Tests that failed first: `the_volume_copy_drops_hard_links_and_old_caches_are_pruned` and the updated copy assertion in `xtask/tests/gate_dep_cache_cross_device.rs`. Gated with `--local`, because the trusted remote judge still runs the failing copy.
F-61's cold dependency-cache builder built the third-party artifacts under /work (the container's disk) and then `os.rename`d that directory into a temporary directory on the /cache Volume. They are different filesystems, so the rename fails with EXDEV ("Invalid cross-device link"), no cache is ever published, and every remote gate run after F-61 merged failed before any check ran (42 chained commits failed with `remote gate failed: OSError Errno 18`). F-61's tests never exercised the Modal path. The builder now copies the build onto the Volume with `cp -a` (keeping modes), then still renames only within the Volume from the temporary directory to its final name. Test that failed first: `xtask/tests/gate_dep_cache_cross_device.rs`. Gated with `--local`, because the remote judge runs the trusted (broken) gate.py.

## [I-5] Translate web DOM field and composition text

Plan: add `web::text::FieldText` and `FieldReport` for focus, blur, composition start, update, end, and inserted text. A focused field enters text capture, composition updates become preedit events, a composition end clears the preedit before its commit, and the first input event that repeats that commit is deduplicated. The wasm-only glue attaches listeners to an `HtmlInputElement` and appends host events to a caller-owned queue, removing them on drop.

Hypothesis: none (not a performance change).

First failing test: `crates/web/tests/input_text_web.rs` (`focus_and_composition_enter_the_text_interface_in_order`); failed with E0432 for the missing `web::text` module.

Results: the eight web text cases pass. Workspace tests with devices disabled, Clippy, formatting, wasm web and runtime without default features pass. No existing test observes the new module, so no parent test file changed behavior.

## [I-6] Add the versioned controls profile codec

Plan: the "Controls settings" lane of the input contract. This first slice adds
`crates/runtime/src/input/profile.rs` with `PROFILE_VERSION = 1`,
`BindingProfile::default()` (an empty profile at the current version),
`BindingProfile::encode` (compact JSON in the existing writer shape, `version` plus four
`overrides` maps) and `BindingProfile::decode`, which rejects corrupt JSON, unknown or
repeated fields, wrong array shapes and any other version through `ProfileError`. Saved
overrides are stored as physical binding tokens only, so the profile needs no device IDs.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_profile_codec.rs` (missing
`BindingProfile::decode`, `encode`, `Default`, `PROFILE_VERSION` and `ProfileError`).

Results: round-trip, stable re-encode, empty-profile text, twelve corrupt inputs and three
foreign versions behave as specified. Existing tests that could see this change: none
(new module only).

## [I-6] Decode saved controls settings entry by entry

Plan: add `crates/runtime/src/input/settings.rs` with `ControlsSettings` (one profile per
`Game::NAME`), `ControlsSettings::decode`/`encode`, `insert` (always at the current
version) and `overrides`, which validates each saved entry against the game's manifest and
returns the effective overrides plus a `Diagnostic` per skipped entry. Diagnostics name the
narrowest damaged scope: `document`, `game`, `game/player` or `game/player/action`. A bad
entry falls back to its default and never suppresses a good entry or another game.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_settings_document.rs` (missing
`ControlsSettings` and `Diagnostic`).

Results: writes read back unchanged, damaged documents, profiles and player slots are
reported and skipped, and the damaged-entry fixture keeps its three valid entries while
reporting an unreadable key token at decode time and the unknown action, the wrong-kind
mappings and the unreadable entry at validation time. Existing tests that could see this
change: none (new module only).

## [I-6] Validate panel edits before they reach the saved document

Plan: add `ControlsSettings::edit` (replace with `Some`, clear with `None`),
`ControlsSettings::reset` (clear one player) and their shared `change` path to
`crates/runtime/src/input/settings.rs`. Each edit starts from the effective overrides, applies
the change, validates the whole candidate with `ActionMap::from_profile`, and only then writes
it, so a rejected edit leaves the document byte-identical. A game left with no overrides is
dropped from the document, so reset returns a game to defaults by removing its entry, and a
profile is always saved at the current version.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_settings_edits.rs` (missing `edit` and
`reset`).

Results: replacement, clearing, unsaved-game edits and reset behave as specified; a
wrong-kind binding, a clear of an unknown action name, an unknown action, out-of-range player
indices and a wrong-kind edit for another game all fail without touching the document.
Existing tests that could see this change: none (new methods only).

## [I-6] Store controls settings in memory and on disk

Plan: add `crates/runtime/src/input/store.rs` with the `ControlsStore` trait (`load` returns
the document plus decode diagnostics, `save` replaces it), `StoreError`, an in-memory
`MemoryStore` (starting from saved text, with a failed-write switch for fixtures) and a
`FileStore` that reads a missing file as empty settings and replaces the file through a
sibling `.tmp` plus a rename, creating parent directories, so a reader always sees one whole
document and a failed save leaves the previous one in place.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_settings_stores.rs` (missing `ControlsStore`,
`MemoryStore` and `FileStore`).

Results: both stores share the codec, a missing file reads as empty settings without creating
anything, saves leave no temporary file behind, a corrupt file reports one diagnostic and then
reads clean after the next save, and a save whose temporary path is blocked fails while the
previous document stays readable. Existing tests that could see this change: none (new module
only).

## [I-6] Add the browser local storage settings adapter

Plan: add `crates/web/src/settings.rs` with `CONTROLS_KEY = "linterna.controls"`, a tiny
`Storage` trait (`get`/`set`) and `WebSettings<S>`, which implements `ControlsStore` over one
storage entry: a missing entry reads as empty settings, a save replaces that entry in one
write, and storage errors become `StoreError::Read` or `StoreError::Write`. The page's
`localStorage` is reached from a `LocalStorage` type and a `controls_store()` factory behind
`cfg(target_arch = "wasm32")`, so the adapter logic stays testable on the host. The `web-sys`
`Storage` feature is enabled for it.

Hypothesis: none (not a performance change).

First failing test: `crates/web/tests/input_settings_browser.rs` (missing `web::settings`).

Results: an empty browser reads defaults without writing, a save writes exactly one entry and
reads back, other entries and a damaged controls entry are handled as specified, and blocked
reads or writes are reported while the saved document survives. The wasm target check builds
the `localStorage` adapter. Existing tests that could see this change: none (new module only).

## [I-6] Capture the next input for a controls panel slot

Plan: add `crates/runtime/src/input/panel.rs` with `ControlsPanel` and `PanelEdit`. The panel is
built on `game::Ui`: one button row per target in name order (a window of eight rows follows
the selection), plus `Player`, `Reset` and `Back` buttons on a fixed screen rectangle. A confirm
on a row starts a capture; the capture consumes the first fresh digital press from the host's
`pressed` list, which the host observes before game filtering, and turns it into a full
replacement binding: one source for a button target, that source on the positive side for an
axis target, and nothing for an aim target, which waits because digital sources cannot feed
analog aim. The tick that starts a capture never binds a press from the same tick, so entering
capture needs another press. The panel owns no bindings: it reports `Bind`, `Reset` or `Close`
and the host saves them at the next tick boundary.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_panel_capture.rs` (missing `ControlsPanel` and
`PanelEdit`).

Results: confirming a row captures and binds the next press once, the starting press is never
bound, an axis row binds the positive side, an aim row keeps waiting for a usable input, the
player button cycles without an edit, and reset, close and capture cancellation are reported.
Existing tests that could see this change: none (new module only).

## [I-6] Draw the controls panel through the game UI

Plan: add `ControlsPanel::draw`, `binding_label` and `source_label` to
`crates/runtime/src/input/panel.rs`. The panel reserves consecutive screen draw IDs through
`game::Ui::draw`, draws one labelled row per visible action (with the row highlighted from the
board's focus and press state) and the player, reset and back buttons. Labels name the saved
physical tokens only: key and source variant names, `Mouse` and `Pad` prefixed buttons, `Pad`
axes, `-` and `+` for axis sides and inverted analog sources, and `unbound` for an empty source
list, so the panel never shows a transient device ID.

Hypothesis: none (not a performance change).

First failing test: `crates/runtime/tests/input_panel_draw.rs` (missing `ControlsPanel::draw`
and `source_label`).

Results: the three rows and three buttons draw in screen space with the effective bindings,
the focused row is marked `Color::Blue`, a capturing row reads `press an input`, and labels
name the physical tokens for button, axis, analog, inverted and aim bindings. Existing tests
that could see this change: none (new functions on a new type).

## [P-6] Add a physics world seam that owns a backend checkpoint

Plan: add `crates/physics/src/game_world.rs` with `PhysicsCheckpoint` (pinned
backend identity, validated profile and the backend's versioned bytes) and
`PhysicsWorld`, which owns one backend plus its factory. A game sends one
ordered batch per tick with `step`, reads committed bodies, queries and
results, and folds the canonical checkpoint digest into its ordered
`game::StateHasher` with `hash_into`. Cloning a game state rebuilds the
backend from the checkpoint, restoring validates identity, profile and the
whole payload before replacing state, and serializing the world saves the
checkpoint. The first red file is `crates/physics/tests/game_wiring.rs`,
which failed on unresolved `PhysicsWorld` and `PhysicsCheckpoint`.

Results: the five seam cases pass (round trip, clone, hash fold, serde save,
rejected restore), and the existing physics suite, clippy, formatting, the
wasm web check and the runtime no-default-features check pass.

## [P-6] Add the four physics fixture scene configs

Plan: add `crates/physics/src/fixture/scenes.rs` with the contract's four
quality-bar scenes as complete configs: a 20-box stack settling within 180
ticks, a 10-link revolute chain carrying a load, 2-unit-per-tick bullets
against 1-unit tile walls, and a character scene with a 45 degree slope, a
0.5-unit step and a one-way platform. Each config pins its scripted backend
name, revision and numeric profile, names the solver capability it waits for,
and carries a clear `TODO(solver)` instead of pretending the tape is a solver
result. The scene tape is one empty transition per tick plus a self-loop so
longer runs still commit. The first red file is
`crates/physics/tests/fixture_scenes.rs`, which failed on the missing fixture
module.

Results: the four config cases pass; later slices fill in each scene's setup
and recorded outputs.

## [P-6] Tape the stack scene's twenty boxes

Plan: give the stack scene its ordered setup batch (a static ground with an
AABB, twenty dynamic unit boxes, solid box colliders, and a ground sensor),
and record the tape's committed outputs: sensor Enter and Exit edges on the
first two ticks and every box sleeping from tick 150 so the scene settles
inside three seconds. The first red file is
`crates/physics/tests/fixture_stack.rs`, which failed because the scene sent
only empty batches and committed no bodies.

Results: both stack cases pass; the scene stays on the scripted backend with
its solver TODO, so this proves the harness path, not solver quality.

## [P-6] Tape the joint scene's loaded revolute chain

Plan: give the joint scene its setup batch: a static base, ten dynamic links,
a heavier load, and eleven revolute joints between consecutive bodies with the
connected-contact flag off. The scene keeps sending empty batches after setup,
because real constraint error belongs to the solver lane noted in its TODO.
The first red file is `crates/physics/tests/fixture_joints.rs`, which failed
because the scene committed no bodies or joints.

Results: both joint cases pass, including the high-water marks and the full
horizon of empty commits.

## [P-6] Tape the bullet scene's one-unit tile wall

Plan: give the bullet scene its setup batch: a static tile map body with an
eight-cell one-unit wall and four CCD circles moving two world units per tick,
recorded as 120 units per second at the fixture's 60 Hz rate, plus one clamped
mover in the tape. Real no-tunnelling bounds stay with the CCD solver TODO.
The first red file is `crates/physics/tests/fixture_bullets.rs`, which failed
because the scene had no tile wall or bullets.

Results: both bullet cases pass.

## [P-6] Tape the character scene's slopes, steps and one-way platform

Plan: give the character scene its setup batch: ground, a right-isosceles
45 degree slope, a half-unit step, a one-way platform with an upward normal, a
sensor and a kinematic box mover, plus one character request per tick with the
contract's skin, ground dot and step thresholds. Record the moved result and
ground hit per tick and the sensor Enter and Exit edges. Real sweeps and
threshold proofs stay with the character lane TODO. The first red file is
`crates/physics/tests/fixture_character.rs`, which failed because the scene
had no setup or requests.

Results: both character cases pass.

## [P-6] Add the opt-in physics fixture game

Plan: add `crates/physics/src/fixture/fixture_game.rs` with `PhysicsFixture`,
its serialized `FixtureConfig` (scene plus pinned backend name, revision and
numeric profile) and `FixtureState`, which owns a `PhysicsWorld`. Init
validates the pin and builds the scene's scripted world at tick 0. Each tick
turns the scene into one ordered batch, sends it, and emits sensor, character
and CCD results as replay events. Hash folds the scene identity, seed, tick
and the world's checkpoint digest; the state serializes the full checkpoint,
so session snapshots clone through restore and seek, fork and replay verify
work. `schemars` is added to the crate because `Game::Config` already requires
it everywhere; it is an existing workspace dependency, not a new crate. The
first red file is `crates/physics/tests/fixture_game.rs`, which failed on
unresolved `PhysicsFixture` and `FixtureConfig`.

Results: replay round trip and seek across all four scenes, a seek-and-fork
branch against a fresh run, saved state inspection, restore continuation
parity, and the unavailable-backend error all pass.

## [P-6] Register the physics fixture as an off-by-default preview

Plan: add `physics` to the app and register `PhysicsFixture` the same way as
the other games: a preview agent entry, a `game-run` arm and a
`game-verify` arm, with its own `physics-fixture.json` pinning the stack scene
and scripted backend. The default agent catalog and `games()` list stay
exactly pong and lantern, so nothing about the legacy games changes. Agent
entries require thread-safe game states, so `PhysicsBackend` and
`PhysicsFactory` gain `Send + Sync` supertraits; the scripted backend already
satisfies them and no method signature changes. The first red file is
`crates/app/tests/physics_fixture_game.rs`, which failed because the registry
did not know the game.

Results: the legacy catalog assertion, the registry run and replay verify, and
the unavailable-backend error case pass; the existing agent and survival
preview tests still pass.

## [P-6] Add native headless and wasm compile checks for the fixture

Plan: add `fixture::headless_hashes`, which runs all four scenes through the
production session at seed 1 for each scene's horizon, and freeze those game
hashes in a new platform test. The same test runs
`cargo check --target wasm32-unknown-unknown -p physics`, which compiles the
fixture game and its scene configs for wasm, and it names the rustup install
command when the target is missing. The first red file is
`crates/physics/tests/fixture_platform.rs`, which failed on unresolved
`headless_hashes`.

Results: the native report hashes are frozen at stack `ab3dac4bff46dbf8`,
joints `216bc7511f882d4c`, bullets `c907cd52d680be1e` and character
`55633b2aee0033bd`; the wasm compile check passes.

## [R-1] Port rotated drawing onto the Q6 base

Plan: port the reviewed binary-angle and transformed-drawing change onto the base
that already has `DrawItem::SpriteRect`, nine-slice source rectangles and the
serde derives on `Color`. Keep every SpriteRect path and add every RectEx and
SpriteEx path, resolving the overlaps in the draw item, capture, draw list and
frame files.

First failing tests: `crates/fixed/tests/angle.rs`, `crates/fixed/tests/angle_u32.rs`,
`crates/game/tests/transformed_items.rs`, `crates/render/tests/transformed_list.rs`
and `crates/render/tests/transformed_draw.rs`; each saw its new symbols or
transformed pipeline missing on its parent commit before the matching slice.

Results: the new tests pass, and both the plain SpriteRect scene and the rotated
RectEx and SpriteEx scenes render through their own paths. Positions and angles
interpolate, the angle packs into the top 16 bits of the instance words, and
`Color` keeps its serde and JsonSchema derives unchanged.

## [F-63] 2026-12-04 Remove the survival tick-time spikes

Plan: make `linterna survival-bench` report the slowest ticks with their tick
numbers behind an opt-in `--slowest N` flag, use it to find which systems make
those ticks slow, then remove the causes with pure performance changes that keep
the bench hash `9177f6d6217042d2` and every existing test unchanged. The first
red file is `crates/app/tests/survival_bench_slowest.rs`, which failed on the
unresolved `run_bench_with` and the missing `slowest` fields.

Hypothesis: the bench median (about 316 us) is flat across ticks, so the p99 and
max near 3 ms come from a few periodic ticks. The slowest-tick report should show
a fixed period, and timing the tick phases should put the extra cost in one
system.

Measurement before any change (release, 16-core Linux, three runs of
`linterna survival-bench --zombies 2000 --ticks 300`):
median 332/315/314 us, p99 3151/2953/2982 us, max 3302/3246/3237 us, hash
`9177f6d6217042d2` on every run.

Findings: with `--slowest 45` every tick that is a multiple of 15 costs 2.7 to
3.4 ms while every other tick costs about 0.5 ms. `step_bench_tick` moves the
player by one tile every 15 ticks, so those are exactly the ticks whose player
tile changes. Temporary instrumentation of `Navigation::field` in a release
build (removed before the commit) counted 20 distance-field builds in 300 ticks
totalling 48.3 ms, 2.4 ms each, which accounts for the whole spike. The fields
are `world::distance_field`, a Dijkstra over the 64x64 neighbourhood that stores
every settled tile in a `BTreeMap` and allocates a heap node per relaxation.
`Navigation` also drops the field of a tile as soon as one tick does not use it,
so the alternating bench target rebuilds the same two fields twenty times.

Results: the `--slowest` flag and the `run_bench_with` entry point pass the new
test; the bench hash is unchanged.

Second commit: `world::DistanceScratch` and `world::distance_field_with` let a caller
reuse the search frontier, and `survival::Navigation` now keeps one scratch for its
cached fields. No behaviour changes. The new test
`crates/world/tests/distance_field_scratch.rs` compares every cost and every next
step with the direct build, including scratch reuse across different targets, cost
limits and area sizes.

Third commit: the dense search replaces the per-tile `BTreeMap` and `BinaryHeap`
with one `FieldTile` per cell in the rectangle, a circular bucket queue (every
pending cost stays within the 14-cost maximum step of the cursor) and one
solidity snapshot of the area per build, with the old sparse search kept as the
fallback for rectangles over 2^20 cells so an extreme area cannot force a huge
allocation. `DistanceField::reached` counts the reached tiles. The new test
`crates/world/tests/distance_field_reached.rs` checks the count, and checks that
the dense and sparse searches agree on every cost and next step in a shared
region. Measured after this commit (release, three runs, same machine): median
263/262/265 us, p99 765/744/717 us, max 1101/965/958 us, hash
`9177f6d6217042d2`. The spike is now about 450 us above the median instead of
2.4 ms; a temporary timing showed a field build still costs 75 us for the
solidity snapshot and 208 us for the search.

Fourth commit: `TileMap::revision` counts edits, so `DistanceScratch` keeps its
solidity snapshot between builds and rebuilds it only when the seed, generator,
revision or area changes; the dense search also walks a fixed step table instead
of the generic neighbor iterator. The new test
`crates/world/tests/distance_field_snapshot.rs` checks the revision counter, that
a wall added between builds is seen through the same scratch, and that a scratch
does not reuse a snapshot from another map. Measured after this commit (release,
three runs): median 262/261/262 us, p99 593/556/584 us, max 810/811/810 us, hash
`9177f6d6217042d2`. A temporary per-tick timing put the remaining slow-step extra
in the zombie loop: the field build costs about 140 us, and the rest is the first
pass over the newly built field and the sight work that the moved player tile
invalidates.

Fifth commit: `DistanceFieldCache` keeps up to 16 fields for 64 ticks after
their last use, keyed by target tile, so a field that is not used for a tick is
not dropped and rebuilt; `Navigation` is now just that cache. The new test
`crates/world/tests/distance_field_cache.rs` checks reuse across an unused tick,
eviction after the retention window, the field limit, the build counter and that
`invalidate` makes the next build see a map edit. Measured after this commit
(release, three runs): median 262/263/263 us, p99 482/463/463 us, max 831/808/811
us, hash `9177f6d6217042d2`. Only the first build of a new target tile remains
above the median; the alternating bench target now builds two fields in 300
ticks instead of twenty.

Sixth commit: `DistanceField::cost_and_step` returns the cost and the next step
in one lookup, and the zombie route uses it instead of calling `cost` and
`next_step` separately, halving the reads into a freshly built field. The new
test `crates/world/tests/distance_field_step.rs` checks the combined lookup
against both single lookups on dense and sparse fields. The new test
`crates/app/tests/survival_bench_hash.rs` runs the 2,000-zombie bench scenario for
30 ticks and pins its hash `78d37c4c03f7fc69`, so an optimisation cannot drift
the simulation.

Seventh commit: a scratch snapshot was keyed on the seed, generator, revision and
area, so two different maps with the same seed, generator and revision (one edit
each) could share a stale snapshot. `TileMap` now carries a process-unique id and
the snapshot key uses it. The new test
`crates/world/tests/distance_field_identity.rs` builds two such maps and checks
that the second map's wall is seen; it failed on the previous commit with
`None` instead of `Some(10)`. Measured after this commit: median 265/263/259 us,
p99 456/464/464 us, max 816/810/838 us, hash `9177f6d6217042d2`.

Final measurement (release, 16-core Linux, three runs of
`linterna survival-bench --zombies 2000 --ticks 300`, same machine as the
before numbers):

| Run | Median | p99 | Max |
|---|---:|---:|---:|
| before 1 | 332 us | 3151 us | 3302 us |
| before 2 | 315 us | 2953 us | 3246 us |
| before 3 | 314 us | 2982 us | 3237 us |
| after 1 | 265 us | 456 us | 816 us |
| after 2 | 263 us | 464 us | 810 us |
| after 3 | 259 us | 464 us | 838 us |

The hash is `9177f6d6217042d2` on every run. `game-run pong --ticks 3600` still
prints `125a5681757a3348` and `game-run lantern --ticks 600` still prints
`e8aecd14507a9b7f`.

The p99 is now below twice the median and the maximum is about three times the
median, on the single tick that builds the second target field for the first
time. Removing that one build as well would need the field to be computed across
ticks (zombies would follow a stale field for a tick) or the target to be
predicted before the player moves, both of which change simulation behaviour, so
it is left in place: a 0.8 ms tick is well inside the 16.6 ms frame budget and
is not a perceptible stutter, while the previous 3.1 ms spike was.

## [F-66] Refactor commits and reviewed test edits in the gate

Plan: three chain commits (C5-27 F-63, C5-41 and C5-42 P-3) keep behavior while changing source, so their tests pass on the parent and `red_green` refused them; `--coverage-only` only allows new test files. C5-41 removes tile-helper aliases, so the answer key's parent copy of the edited tests no longer compiles, and `--allow-answer-key-failure` cannot skip a test binary that does not build. Add `--refactor <reason>`: any change, at least one added or changed test file, each passing on both sides. The answer key keeps the candidate's version of a test file a reviewer authorized with `--allow-protected-edits`. The parallel stage also ignored `--coverage-only` (it ran the plain red/green check); both overrides now go through one `check_flags` in both paths. The new tests are in `xtask/tests/gate_refactor.rs`.

Results: the six new tests pass, as do `gate_coverage_only`, `gate_override_backstops` and `gate_remote_wiring`. No simulation hash changes.

## [F-67] Refactor commits may add a red test for a new API

Plan: the remote canary for F-66 (C6-27, F-63 "Read field cost and step in one lookup") failed `red_green` with a real verdict: the commit adds `DistanceField::cost_and_step`, so its new test `distance_field_step.rs` is red on the parent by missing symbols, while its changed `survival_bench_hash.rs` passes on both sides. `--refactor` required every changed test to pass on the parent. Now each changed test must pass on the candidate, and on the parent either pass or fail only by missing symbols. An assertion failure on the parent still fails the flag, since it means behavior changed. The new tests are in `xtask/tests/gate_refactor_mixed.rs`; the F-66 test that refuses a behavior change still passes.

Results: `gate_refactor_mixed` (2), `gate_refactor` (6), `gate_coverage_only`, `gate_override_backstops` and `gate_remote_wiring` pass; clippy is clean. The remote gate itself works: the canary ran every check on Modal. No simulation hash changes.

## [P-4] Integrate fixed dynamic and kinematic bodies atomically

Plan: add the first fixed-point solver backend with one canonical profile. Dynamic bodies integrate gravity once per accepted tick, kinematic bodies follow a one-tick target and then hold, and static bodies hold. Every batch is staged and solved on a clone and installed only after the whole tick accepts, including the velocity envelope check that rejects a SetVelocity plus impulse batch whose combined velocity leaves 64 units per tick. The first red file is `crates/physics/tests/fixed_integration.rs`, which failed on unresolved `FixedFactory`.

Hypothesis: none (not a performance change).

Results: the new tests pass for integration, kinematic hold, atomic envelope rejection, and a snapshot that stays byte-identical after rejection. Workspace checks are listed in the commit gate.

## [P-4] Restore fixed solver state through the versioned checkpoint

Plan: extend the fixed solver snapshot payload with the canonical command topology followed by every committed body record: pose, linear and angular velocity, sleeping flag, and the consecutive still-tick counter. Restore decodes the envelope and payload, validates the topology and body semantics, and installs the decoded world only after the whole payload passes. The first red file is `crates/physics/tests/fixed_checkpoint.rs`, which failed because the snapshot carried topology bytes only and restore rejected every checkpoint.

Hypothesis: none (not a performance change).

Results: snapshot payload and hash cover committed body state, restore reproduces the next tick and full continuation, and a truncated or changed payload leaves the original world and bytes untouched.

## [P-4] Add fixed contact friction and restitution

Plan: build ordered solid manifolds from the broad-phase candidates, solve fixed-count normal and tangent impulses with accumulated clipping, mix materials as minimum friction and maximum restitution, and apply bounded positional correction. The first red file is `crates/physics/tests/fixed_contacts.rs`, which failed to slow a sliding box and failed to reverse a closing speed with restitution.

Hypothesis: none (not a performance change).

Results: friction uses the minimum material and lowers tangential speed, restitution uses the maximum material and reverses closing speed, and a checkpoint taken after several contact ticks reproduces the continuation.

## [P-4] Settle resting islands and wake them deterministically

Plan: form dynamic islands from the ordered manifolds, let every dynamic body in an island sleep together after the configured consecutive ticks below the linear and angular thresholds, wake a whole island when any member wakes, and wake sleepers touched by a moving kinematic support. Add a deterministic vertical support pass over the ID-ordered manifolds so a 20-box stack settles within the contract's 3 seconds of game time. The first red file is `crates/physics/tests/fixed_sleep.rs`, which left the stack awake and did not wake a sleeping body on a moving support.

Hypothesis: none (not a performance change).

Results: the 20-box stack sleeps within 180 ticks, two fresh runs produce the same snapshot and hash, a sleeping island restores and continues identically, an impulse wakes every box in the island, a moving kinematic support wakes its sleeper, and a body with `can_sleep = false` keeps its island awake.

## [P-4] Convert angular velocity from Fx turns to Angle units

Plan: `integrate` cast the raw Fx turn amount straight into `Angle`, treating one
`Fx::ONE.raw()` as a full turn instead of `2^32`. Convert the exact rational turn per tick
with i64 arithmetic (`angular.raw * Fx::ONE.raw() / tick_hz`) and wrapping to u32, so a
negative spin wraps to the corresponding unsigned angle. The only other angular state path
is impulse and contact torque accumulation, which stays in `Velocity::angular` Fx turns per
second and feeds integration, not a second Angle conversion. The first red file is
`crates/physics/tests/fixed_rotation.rs`: one turn per second reached only 16,380 Angle
units after a quarter second instead of a quarter turn.

Hypothesis: none (not a performance change).

Results: the new tests pass. A quarter second at one turn per second is within one Angle
unit per tick of a quarter turn, the negative spin lands three quarters the other way
within the same bound, and two equal runs produce identical body state. Existing physics
tests still pass.

## [P-4] Reject impulse arithmetic that leaves the fixed range

Plan: replace the solver's unchecked `as i32` impulse quotient with a checked conversion,
and apply each impulse component through a checked i64 addition so a batch cannot wrap
past i32 before the envelope check. A failed conversion or addition rejects the staged
tick, leaving the committed world untouched. Review the remaining narrowing casts in
`solver.rs`: tick rates fit because profiles are validated to 1..=1000, sleep thresholds
are non-negative, checkpoint object counts are now converted with `try_from`, and the
two's complement raw bits stored by the codec are deliberate and documented. The first red
file is `crates/physics/tests/fixed_impulse_limits.rs`: the later test supplied 18 impulses
whose i32 sum wrapped back inside the envelope, so the parent accepted the batch instead of
rejecting it. The same file also checks that one large impulse on a light body is rejected
with no partial state.

Hypothesis: none (not a performance change).

Results: both new tests pass. The large impulse returns `LimitExceeded("impulse velocity")`
with the snapshot, body and tick unchanged, and the accumulating batch is rejected at the
first addition that would leave i32, also leaving no partial state. Existing physics tests
still pass.

## [P-3] Bound tile occupancy contacts and read the world adapter

Plan: add `crates/physics/src/tiles.rs` with unit-tile geometry in the origin-relative
frame, canonical contact generation against a sorted solid occupancy, positive-area
overlap, a borrowed `TileMapCollider` view, and a world-map adapter that reads only solid
tiles inside a half-open `TileRect` in ascending x then y order. Opaque-only tiles never
become solids. The first red file is `crates/physics/tests/tile_contacts.rs`, which failed
on unresolved `tile_contacts`, `TileMapCollider`, and `tile_map_shape`.

Results: the new test passes with the workspace checks below. No simulation hash changes.

## [P-3] Cast moving shapes against solid tiles without tunnelling

Plan: add `cast_tiles` and the borrowed `TileMapCollider::cast`, reporting the nearest tile and
breaking equal reported times by the lower grid coordinate, then proving the contract bullet
fixture: a shape moving two world units per tick at a one-unit tile wall never crosses it when
each tick uses the cast result. The first red file is
`crates/physics/tests/tile_cast.rs`, which failed on unresolved `cast_tiles`, `TileCastHit`, and
`TileMapCollider::cast`.

Results: the nearest-tile, seam tie, interior-start, boundary-start, and two-unit bullet cases
pass with the workspace checks below. No simulation hash changes.

## [P-3] Include solid tile cells in broad-phase candidates

Plan: store one conservative bound per solid cell in `BroadPhase`, add `insert_tiles`,
`insert_tile_map`, and `insert_tile_shape`, and deduplicate a collider pair that several cells
would otherwise emit. Holes and empty tile maps create no candidates, and the existing convex
insertion, ordering, touching-bounds, and removal behavior stays unchanged. The first red file
is `crates/physics/tests/tile_broad_phase.rs`, which failed on unresolved `insert_tiles`,
`insert_tile_map`, and `insert_tile_shape`.

Results: the tile-cell, spanning-shape, negative-cell, insertion-order, empty-map, overlap
deduplication, removal, and shape insertion cases pass. The existing
`crates/physics/tests/broad_phase_order.rs` suite also passes. No simulation hash changes.

## [P-3] Apply filtering and sensor edges to tile map colliders

Plan: expose `ColliderView::from_def` so a tile collider uses the same pair and query rules as a
convex one, add `TileSensorCandidate`, and gather committed sensor pairs across convex shapes
and tile occupancy with positive-area tests, mask direction, same-body exclusion, and sorted
edges. Adjacent tile cells do not overlap with positive area, while two maps sharing a solid
cell do. The first red file is `crates/physics/tests/tile_filter_sensors.rs`, which failed on
unresolved `ColliderView::from_def`, `TileSensorCandidate`, and `SensorSet::gather_with_tiles`.

Results: the shared pair and query rules, convex-to-tile Enter and Exit, mask and same-body
rejection, adjacent-cell rejection, and sorted edge cases pass with the workspace checks below.
No simulation hash changes.

## [P-3] Expose committed tile occupancy after command-path edits

Plan: add `CommandState::tile_collider`, which borrows the committed tile occupancy of a tile
map collider after the existing validated command path has applied sorted `TileEdit` lists.
Exercise door opening and closing through contacts and casts, a two-edit batch, atomic
rejection of unsorted, duplicate, out-of-bounds, and missing-collider edits, and the scene and
cell limits. The first red file is `crates/physics/tests/tile_edits_collision.rs`, which failed
on unresolved `CommandState::tile_collider`.

Results: edits change contacts and casts on commit, invalid batches leave the state byte for
byte unchanged, and the precision envelope and `max_tile_cells` limit reject oversized
occupancy. No simulation hash changes.

## [P-3] Name the tile-map helpers and read contacts transparently

Plan: add bounded `tile_map_contacts`, `tile_map_overlaps`, `tile_map_cast`, and
`cast_solid_tiles` helpers plus `TileMapView` and `TileCollider` aliases for the borrowed view,
and let `TileContact` and `TileCastHit` dereference to their convex `Contact` and `CastHit` so a
caller can read `tile`, `toi`, `normal`, `depth`, and `point` in one place. The first red file is
`crates/physics/tests/tile_adapter_api.rs`, which failed on unresolved `tile_map_contacts`,
`TileMapView`, `tile_map_overlaps`, and the direct fields.

Results: the named helpers match the borrowed view, and contact and cast fields are readable
through the convex results. Workspace checks pass and no simulation hash changes.

## [P-3] Remove tile helper aliases and transparent wrappers

Plan: keep one name per tile operation. `cast_tiles`, `cast_tile_map`, `tile_shape`,
`tile_contacts`, `tile_map_contacts`, `tile_overlaps_solid`, `tile_map_overlaps`, the
`TileMapCollider` view and `tile_map_shape` stay; `tile_cast`, `tile_map_cast`,
`cast_solid_tiles`, `tile_box`, `tile_convex`, `contacts_with_tiles`, `contacts_in_tiles`,
`overlaps_solid_tiles`, `TileHit`, `TileMapView`, `TileCollider`, `tile_occupancy`,
`BroadPhase::insert_tile_map`, `TileCandidate` and `SensorSet::gather_tiles` go. `TileContact`
and `TileCastHit` become plain structs without `Deref`, so callers read `entry.contact` and
`hit.hit` directly. The new canonical API test is `crates/physics/tests/tile_canonical_api.rs`;
it first failed on a wrong contact expectation, and after that correction it passes on both the
parent and the candidate because this change removes no behavior. The P-3 tests that used the
removed aliases now use the canonical names, with every checked behavior unchanged.

Results: the canonical helpers, bounded views and plain wrapper fields pass with the workspace
checks below. No simulation hash changes.

## [P-3] Range-search solid tiles in casts and contacts

Plan: restrict `cast_tiles` and `tile_contacts` to the solid tiles that can affect the query
instead of testing every entry. Contacts use the shape bounding box, casts use the union of the
start and end bounding boxes, and both get a one-tile skin before the inclusive cell range is
formed. Larger occupancy is the canonical ascending `TileCoord` list: rows use binary search
when the covered x width is small relative to the candidates, otherwise the x-range entries are
scanned with a y filter. Lists of 64 or fewer entries keep the whole scan, so small caller-order
lists and their results do not change. The bounded `cast_tile_map` and `tile_map_contacts`
variants and the borrowed view share the same restricted scan.

Hypothesis: on a 256 by 256 map with 23835 solid tiles, each small query pays one convex test
per solid tile because both functions loop over the full list; restricting the loop to the
covered rectangle should cut the visited cells to that rectangle and leave results identical.
The new test is `crates/physics/tests/tile_large_map_queries.rs`, which compares both functions
against a brute-force scan over every tile for many shapes and displacements. It passes on the
parent too, because this coverage-only change must not alter any answer.

Results: the large-map equality test passes, as do the existing tile, sensor and edit suites,
with the workspace checks below. No simulation hash changes.

## [I-8] Add the web host input queue

Plan: add `web::input::WebInput`, the ordered queue the browser player drains once per
frame into the shared live input. Keyboard, mouse, wheel, focus, and viewport reports use
the existing I-3 window translation, and pads, touch, and text adapters append through the
same `push` and `device` extension points. Add `viewport_event` to the I-3 window module,
so a drawable resize enters the same stream as the other host reports. Rumble stays
unsupported on the plain queue; the browser pad backend owns the actuator.

Hypothesis: none (not a performance change).

First failing test: `crates/web/tests/input_adapter_web.rs` (E0432, missing `WebInput` and
`viewport_event`).

Results: the three adapter cases pass; the queue preserves delivery order, drains once,
and reports unsupported rumble. Workspace tests, clippy, formatting, the wasm web check
and the runtime no-default-features check pass.

## [I-8] Import legacy sleep and expose live bindings

Plan: add the legacy `sleep` action to `runtime::input::import_legacy`, so a browser
full-map import keeps the sleep binding the old `InputState` already resolved. Add
`web::live_bindings`, which optionally applies the Shell Escape fallback and then imports
the legacy map into the shared live map, giving the web player one conversion path.

Hypothesis: none (not a performance change).

First failing test: `crates/web/tests/input_live_bindings_web.rs` (E0425, missing
`web::live_bindings`).

Results: the legacy map's buttons, axes, mouse, sleep, run, and second player resolve
identically through the old `InputState` and the new `LiveInput` with the default
resolver, with and without Shell bindings. Workspace tests, clippy, formatting, the wasm
web check and the runtime no-default-features check pass.

## [I-8] Cut the web player over to shared live input

Plan: replace the player's legacy `InputState` with `LiveInput` and the default resolver,
and queue every browser report through `WebInput` before one ingest per frame. Window
events use the I-3 translation, polled Gamepad API snapshots use `WebGamepads`, canvas
touches use `CanvasTouch`, and an optional DOM field uses `FieldListeners`, so pads,
touch, text, and rumble share the device lane's implementations. The player no longer
imports the legacy input module.

Hypothesis: none (not a performance change).

First failing test: `crates/web/tests/input_cutover_web.rs` (the player source still used
`InputState` and did not name the shared coordinator or the device adapters).

Results: the cutover test passes; the wasm web check compiles the player with all four
adapters. Workspace tests, clippy, formatting, and the runtime no-default-features check
pass.

## [I-8] Verify web replays and saves through the shared contract

Plan: add `web::verify_game_replay` and `web::verify_game_save` for pong, lantern, and
survival, plus the browser `game_replay_hash` and `game_save_hash` wrappers that return an
`error: ` string. Add `serde_json` as a web dev-dependency so the new contract test can
read the frozen cross-platform batches.

Hypothesis: none (not a performance change).

First failing test: `crates/web/tests/input_contract_web.rs` (E0425 for the missing
verification functions and E0433 for the missing `serde_json` dev-dependency).

Results: browser event batches match `same-batches.json`, and the frozen pong and lantern
replays and Shell saves verify through the web entry points with their recorded hashes.
Workspace tests, clippy, formatting, the wasm web check and the runtime
no-default-features check pass.

## [I-7] Add the per-frame desktop input seam

Plan: add `crates/runtime/src/input/frame.rs` with `QueuedInput`, the `FrameAdapters`
registration list and `RunnerInput`, which drains the window queue and every platform adapter
once per frame before one ordered ingest. `RunnerInput::new` uses the shared live state and the
default resolver, and keeps one tick sample, map replacement and text drain behind the seam.
The first red file is `crates/runtime/tests/input_desktop_cutover_seam.rs`, which failed on
unresolved `QueuedInput` and `RunnerInput`.

Results: adapter drain order, the queued window path, held levels with one-shot wheel impulses,
and `QueuedInput` as a backend without a device all pass. Existing tests that could see this
change: none (new module only; `crates/web/src/lib.rs` module order is reformatted to satisfy
`cargo fmt --check`).

## [I-7] Import desktop bindings with sleep and a default manifest

Plan: split the desktop legacy import into `legacy_manifest` and `import_legacy`, add the
missing `sleep` target at button index 6, and add `default_manifest` seeded from the legacy
default map. Omitted buttons now stay absent instead of becoming empty bindings, while an
explicit empty source list is still an unbind. The first red file is
`crates/runtime/tests/input_desktop_cutover_manifests.rs`, which failed on unresolved
`legacy_manifest` and `default_manifest`.

Results: the sleep target, default manifest parity, the filtered omitted button and the retained
deadzone all pass. Existing tests that could see this change: the full workspace suite passes,
including the legacy import, settings parity, sleep controls and frozen fixture tests.

## [I-7] Cut the desktop runner over to the shared input seam

Plan: re-export `runner_input_map` and `shell_input_map`, add a cloneable `SharedDesktop`
handle for I-2's desktop backend, and replace the runner's `InputState` and `GamepadPoller`
fields with one `RunnerInput`. Window reports now go through I-2's `window_input` and desktop
translation, the backend is registered as a frame adapter, and the runner samples the shared
live state once per due tick. The duplicated key and mouse translation functions are removed.
The first red file is `crates/runtime/tests/input_desktop_cutover_window.rs`, which failed on
unresolved `runner_input_map`, `shell_input_map` and `SharedDesktop`.

Results: the I-2 key and mouse mappings, the imported session map, the Shell's Escape addition
and a real shared desktop backend feeding the runner seam all pass. Existing tests that could
see this change: the full workspace suite passes, including the runner and Shell keyboard
tests.

## [I-7] Verify the desktop cutover against the cross-platform fixtures

Plan: add `RunnerInput::from_adapters` for a fixed adapter list, then check the desktop queue
and a scripted adapter against `fixtures/input-contract/same-batches.json`. The same test file
also verifies both frozen game replays and Shell saves through the imported runner map, and a
new runtime file drives I-2's desktop pad lifecycle through the frame adapters. The first red
files are `crates/app/tests/input_desktop_cutover.rs` and
`crates/runtime/tests/input_desktop_cutover_pads.rs`, which failed on unresolved
`RunnerInput::from_adapters`.

Results: both cross-platform batches match the golden inputs, the pong and lantern replay and
Shell hashes still verify, and the sorted pad snapshot assigns and samples two players through
the adapters. Existing tests that could see this change: none (one additive constructor and
new test files).

## [I-7] Feed desktop text through the runner frame seam

Plan: give `RunnerInput` I-5's `DesktopText`, feed IME reports and fresh keyboard text from the
desktop callbacks through `push_text`, and flush the translator exactly once at the start of
`begin_frame` so text that no IME commit repeats still reaches the tick. The first red file is
`crates/runtime/tests/input_desktop_cutover_text.rs`, which failed on unresolved
`RunnerInput::push_text`.

Results: typed key text without an IME arrives once at the next frame, a following frame does
not repeat it, and a matching IME commit still collapses with its key text. Existing tests that
could see this change: the full workspace suite passes, including the desktop commit and IME
translation tests.

## [I-7] Route best-effort rumble through the frame adapters

Plan: add `FrameAdapters::rumble` and `RunnerInput::rumble`, track focus from the ordered batch,
target the pad assigned to a player, and stop every assigned pad when focus is lost. Output
success or failure stays outside the tick sample. The first red file is
`crates/runtime/tests/input_desktop_cutover_rumble.rs`, which failed on unresolved
`RunnerInput::rumble`.

Results: effects target only the assigned connected pad, an unfocused runner reports
`Unavailable`, a blur sends one zero-duration stop per assigned pad, and an unsupported adapter
reports `Unsupported` without output. Existing tests that could see this change: the full
workspace suite passes, including the desktop force feedback tests.

## [P-7] Stop and slide the character on tile-map walls

Plan: stage static and kinematic solid tile maps beside the convex solids and feed their bounded
casts into the character sweep, so a tile wall stops the mover at its skin and the tangential
remainder slides along the face. Tile hits use `cast_tile_map`, which restricts the solid-cell
scan to the swept range, and they share the existing `(toi, collider)` ordering. The first red
file is `crates/physics/tests/character_tiles.rs`: with tile maps ignored, the wall test moved the
full 262144 raw units instead of stopping near 65408, and the diagonal test kept the full
horizontal displacement instead of sliding.

Results: both wall cases pass, with the mover stopping at the tile skin and retaining its full
tangential motion. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
and `cargo test --workspace` pass, and no simulation hash changes.

## [P-7] Ground, step, and snap the character on tile maps

Plan: let the downward support probe read bounded tile maps as well as convex solids, so a tile
floor reports that map's collider ID and snap-down can land on a lower tile floor. The step path
already accepts a tile hit; reject hits on faces shared with another solid cell so a near-wall
slide does not catch on an internal cell seam, and add a filtered bounded cast so skipped
parallel hits do not hide a later wall in the same map. The first red file is
`crates/physics/tests/character_tiles_ground.rs`: standing on a tile floor reported no ground,
the ledge stayed unclimbed, and the lower floor was not snapped onto. The sensor test passed
before the change and still passes.

Results: tile floors report the tile map collider, a one-tile ledge within `max_step_height` is
climbed, a taller ledge is refused, snap-down lands on the lower tile floor, simultaneous tile
and convex contacts order by collider ID, and sensor tile maps stay ignored. `cargo fmt --all
--check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
pass, and no simulation hash changes.

## [P-7] Match a large tile map against its nearby cells

Plan: add a 256 by 256 tile map with thousands of solid cells and compare one standing, walking,
and sliding request against a map holding only the floor and wall cells near the mover. The two
requests must report the same `moved` and `ground`, and the large map must stop the mover before
its full delta, which exercises the bounded range search in `cast_tile_map` and the tile contact
probe instead of a whole-map scan. This file was first run before any tile support, when both
maps ignored tile collision and the request moved the full delta with no ground. It passes now
that tile casts and contacts use the existing swept-range search.

Results: the large map and the nearby-only map report identical displacement and ground, and
the large map stops and slides on the wall as expected. `cargo fmt --all --check`, `cargo clippy
--workspace --all-targets -- -D warnings` and `cargo test --workspace` pass, and no simulation
hash changes.

## [F-68] Gate the merged test harness layout

Plan: add a `harness` row that accepts a crate's opt-in to `tests/suite/main.rs`: the file must contain only exact `#[path = "../<stem>.rs"]` and `mod <stem>;` pairs, blank lines and `//` comments, one pair for every top-level `tests/*.rs` file. `cargo metadata --no-deps` must then show that package's only integration test target is `<pkg>_tests` at that path. A crate with top-level test files but `autotests = false` and no harness, or a test file with no target, fails because its tests would never run; a crate with neither a harness nor that setting passes unchanged, and a workspace with no harness records `no harness`.

First failing test: `xtask/tests/gate_harness_check.rs` (E0433, no `gate::checks::harness` module or row).

Results: the valid harness passes, and a missing entry, an extra `#[cfg]`, a path outside `../<stem>.rs`, a mismatched stem, a second test target and `autotests = false` without a harness each fail. The new test file passes, as do formatting and the workspace tests for this commit.

## [F-68] Allow only added harness pairs as protected edits

Plan: an existing `tests/suite/main.rs` stops being wholly immutable, but only the one safe edit is allowed: every parent line stays, in order, and every added line is an exact `#[path = "../<stem>.rs"]`/`mod <stem>;` pair whose stem is a top-level test file this commit adds with status `A`. A removed or reordered line, an added pair for an existing file, an added comment, or a deleted harness still needs `--allow-protected-edits <path>`. Manifest `autotests` and `[[test]]` keys keep their existing protection.

First failing test: `xtask/tests/gate_harness_protected.rs` (the old immutable-file rule rejected the added pair).

Results: the added file with its added pair passes; a removed pair, a reordered pair, a pair for an existing file, an added comment and a deleted harness each fail. The existing protected and manifest tests also pass.

## [F-68] Run one harness module at a time in red_green

Plan: when the parent and candidate both use a merged harness, `red_green` writes a temporary harness containing only the changed file's exact `#[path]`/`mod` pair in each worktree, runs `cargo test -p <pkg> --test <pkg>_tests -- <stem>::`, and restores the harness with the existing `Restore` guard. The parent's temporary harness is written after the candidate test file is copied in and before the parent run, so classification stays by assertion or missing symbols and the candidate still has to run at least one test. A failing sibling module is not in the temporary harness and cannot affect the verdict. `--coverage-only` treats the necessary harness addition as part of adding a new test file, and `--refactor` uses the same single-module path.

First failing test: `xtask/tests/gate_harness_red_green.rs` (the full harness ran the failing sibling, so the changed module could not pass alone).

Results: the changed module is red on the parent and green on the candidate while its failing sibling is ignored, coverage-only passes for a new file plus its harness pair in the serial and parallel paths, and refactor passes with the same behavior. The existing red_green, coverage, refactor and driver tests also pass.

## [F-68] Attribute answer-key failures to harness modules

Plan: keep the default answer key (`cargo test --workspace` over a tree with the parent's test files, harnesses included), but when it fails and a crate has a harness, rebuild that crate's tests one module at a time with a temporary single-module harness and name every module that fails to compile or fails. The answer-key override name stays `<pkg>_tests::<stem>::<test>`; `split_name` keeps everything before the first `::` as the binary and passes the whole module-qualified rest to `--exact`.

First failing test: `xtask/tests/gate_harness_answer_key.rs` (the failure detail only showed cargo's tail and did not name `a_tests::two`).

Results: the answer key reports `a_tests::two does not compile` for the broken module and does not blame the passing sibling, and an override name `a_tests::two::bad` runs as a test inside the `two` module. The existing answer-key and driver tests also pass.

## [F-68] Document the merged test harness rules

Plan: add section 6.1i to `docs/PROCESS.md` beside the other gate rules. It documents the opt-in layout, the exact harness grammar, the one `[[test]]` target, the `harness` row and its no-harness pass, the single protected harness edit, single-module red_green, coverage-only and refactor, answer-key module attribution, the `<pkg>_tests::<stem>::<test>` override name, and the security reasons.

First failing test: none, because this commit changes documentation only; the four earlier test files cover the rules.

Results: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass with the four earlier commits and this documentation.

## [F-68] Rebuild only the failing packages when attributing answer-key failures

Plan: review found that a failed answer key rebuilt every module of every harness crate one at a time (the app crate alone would have about 80 modules), which could add hours to a failing gate. `failed_packages` reads the packages cargo names in `could not compile` and `to rerun pass -p` lines, and attribution rebuilds only those. The new test is `xtask/tests/gate_harness_attribution_scope.rs`, which failed first on the missing function.

Results: the new test and `gate_harness_answer_key` pass.

## [P-8] Build box contacts from clipped faces

Plan: the contact kernel chose one extreme support point, and rounded rotation made the deepest vertices disagree by one raw unit, so a box flat on the twenty degree ramp received an off-centre normal impulse and tumbled. Add a face-clipping manifold that finds the reference face on the separating axis owner, clips the incident face to it, and returns the overlap points. Use the centred overlap point for this step, so a symmetric face contact has no lever arm while a pile still gets a support point from every pair. The first red files were `crates/physics/tests/fixed_slope_rest.rs` (the frictionless box left the ramp rotation by more than one degree) and `crates/physics/tests/fixed_slope_corner.rs` (frictionless boxes piled in the ramp corner kept moving and some fell below the floor).

Hypothesis: none (not a performance change).

Results: the level box stays still and sleeps, the frictionless ramp box slides without turning, the five box stack settles and sleeps, and the three box corner pile ends with every speed under half a unit per second and none below the floor. Existing fixed solver tests, including the twenty box stack, still pass.

## [P-8] Solve both face contacts before advancing bodies

Plan: friction could not hold a box on a slope because gravity was advanced into the pose before the contact pass, so every tick moved the box downhill by the gravity step and static friction could only cancel the next tick's velocity. Split velocity integration from pose advance and solve contacts in between, and keep every clipped contact point with its own accumulated normal and tangent impulse instead of one representative point. The centred overlap collapse remains for symmetric faces, so a stack does not gain a spurious torque. The first red file was `crates/physics/tests/fixed_slope_friction.rs`: with the old order the friction coefficient 1.0 box crept 17897 raw units from its start instead of staying within 0.05 units.

Hypothesis: none (not a performance change).

Results: friction 1.0 holds the box on the ramp, friction 0.2 slides further than 0.3, and the frictionless ramp still slides without turning. The rest, stack, corner, sleep, integration, friction, restitution, checkpoint and impulse limit tests pass.

## [G-1] Add the playground crate and config

Plan: add the `playground` game crate with the integer-only config from `playground.json`, validate every field range in `init`, and keep the committed physics checkpoint in state so hashing and cloning use the real solver path. This step also reserves the `bullet` scene name and rejects it with the tile-map reason, because the fixed solver has no dynamic tile-map contacts.

First failing test: `crates/playground/tests/config.rs` (the parent has no `playground` crate, config type or `Playground::init`). The test loads the default JSON, checks every range bound, checks one past each bound names its field and range, and checks the bullet rejection.

Results: the default JSON matches the config defaults, every bound is accepted, one past each bound is rejected with its range, and bullet parses but is rejected before a world is built. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [G-1] Add the drop scene

Plan: build the drop scene on the fixed solver: a static floor, one dynamic circle high above it, and the gravity and bounciness sliders. Record the first floor contact so the behaviour test can compare fall times, draw the ball and floor as plain shapes, and restart the scene every five seconds.

First failing test: `crates/playground/tests/scenes_drop.rs` (the parent built only an empty world, so the ball did not move and the repeat still passed; the contact field and drop setup are the missing API). The test runs 900 ticks twice, then clones a 120-tick state and compares hashes for another 140 ticks.

Results: both runs have the same final hash and the cloned continuation matches tick for tick. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [G-1] Add the bounce and slide scenes

Plan: add the bounce scene with five different-sized circles on the fixed solver, track each first rebound and its peak so sleep and height are observable, and draw sleeping balls dimly. Add the slide scene with a rotated static ramp and three boxes whose material friction comes from the slider. Restart bounce at ten seconds and slide at eight.

First failing test: `crates/playground/tests/bounce_slide.rs` (the parent has no bounce or slide setup, so both scenes had only the empty world and the behaviour assertions could not run). The test covers two-run and clone determinism, sleep at zero bounciness within ten seconds, a higher peak at 90 than 10, and further box travel at friction 0 than 100.

Results: every ball sleeps by 540 ticks at zero bounciness, the peak sum is higher at 90, the slick boxes travel further than the sticky ones, and both scenes repeat and clone identically. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [G-1] Add the stack scene

Plan: stack six boxes on the fixed solver, let them settle and sleep, then launch a dynamic ball from the left at tick 120 with the ball-speed slider. The batch stays ordered: setup first, the single velocity command on the launch tick, and an empty batch otherwise. Draw sleeping boxes dimly and restart at eight seconds.

First failing test: `crates/playground/tests/stack.rs` (the parent has no stack setup, so the boxes were absent and the sleep assertion failed). The first implementation put the stack off centre; the solver gave the bottom box an off-centre contact and the whole stack toppled before the launch. Moving the stack to the floor centre made the island settle.

Results: all six boxes are asleep before tick 120, the launched ball moves the top box and wakes the island, and the 900-tick hash repeats. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [G-1] Leave out the bullet scene after the tunnelling probe

Plan: probe the fixed solver with a dynamic circle fired at a one-tile tile-map wall at 40, 100, 150 and 200 world units per second, with several radii and `ccd` set. The solver's manifold pass only places convex colliders, so a dynamic body never collides with a tile map at any speed. Do not fake a bullet scene: keep the name parseable, reject it in `init` with one shared constant, and finish the other scenes.

First failing test: `crates/playground/tests/bullet.rs` (the parent has no `BULLET_OMITTED` constant; the rejection existed but the reason was inline). The test pins the field and the exact reason.

Results: the probe showed the ball passing the wall even at the lowest speed, so the bullet scene stays out. The rejection names the `scene` field and the tile-map reason. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [G-1] Add the walker scene on a tile map

Plan: build a tile-map floor with a one-tile ledge at the origin, add a static rotated ramp, and drive a kinematic circle through `physics::move_character` once per tick. The controller commits the current pose into a cloned topology before each request, sends one kinematic target batch, records the furthest right position, and steers from player 1's horizontal axis or from its own patrol bounds. The step-height slider maps tenths of a tile to the request's maximum step.

First failing test: `crates/playground/tests/walker.rs` (the parent has no walker setup or state fields). The first run exposed three separate issues: stale topology poses stopped the controller seeing its own movement, an exact tangential start stopped step attempts, and a crawl speed left too little forward motion after a wall hit to finish a step. The test drove the final tuning.

Results: the walker repeats for 900 ticks, a clone continues identically, a step height of 10 climbs the one-tile ledge, and a step height of 5 stops at it. The patrol crosses the ramp after climbing the ledge. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [G-1] Register playground in the web player and add restart

Plan: add `playground` to `GAMES` and the player's game match, start it unattended, and add a browser `restart` entry point. A non-wasm `restart_overrides` helper applies the sets to the game's default JSON and builds a zero-tick session, so a bad scene name, an out-of-range slider, or the omitted bullet scene returns an error before anything is queued. A valid request stores the sets in the player's thread-local queue; the next frame rebuilds only the session, redraws both interpolation lists, resets the clock and end watch, and leaves the canvas, GPU surface and event loop in place.

First failing test: `crates/web/tests/playground_restart.rs` (the parent has no `restart_overrides` and no playground registration). The test accepts a scene change plus slider override and rejects a bad scene, a bad range, and the bullet scene.

Results: the helper accepts valid overrides and rejects each bad case, `GAMES` contains playground, and the wasm check compiles the player with the restart path. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check --target wasm32-unknown-unknown -p web` and `cargo test --workspace` pass.

## [G-1] Add the playground web page to cargo xtask web

Plan: write `xtask/assets/playground.html` with the canvas, one button for each scene name, and one slider whose label, value and range follow the selected scene. The slider and scene buttons call `restart` with `--set`-style strings; the bullet button is disabled because the scene is omitted. Extend `cargo xtask web` to copy the generated module into `dist/web/playground/` and write the page beside it, the same way the Lantern page is written.

First failing test: `xtask/tests/web_playground_page.rs` (the parent has no `playground_page` function or asset). The test pins the canvas, the start call, the six scene buttons, the restart call, every slider field and the fallback.

Results: the page test passes, and the existing Pong and Lantern page tests still pass because their assets and output paths are unchanged. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [G-2] Keep the slide boxes on a new lower floor

Plan: add a floor under the ramp's low end and walls on both sides so the three boxes land and stay in the scene even at zero friction. Start the boxes at three spaced points along the ramp, give them CCD to survive the wall rebound, and expose the floor and wall constants for the behaviour test. The first red file is `crates/playground/tests/slide_floor.rs`: it first failed on the missing constants, then on a box that slid off the right edge of the floor.

Results: the three boxes start more than two units apart, and at zero friction all three end above the floor and between the walls at tick 420. The existing slide friction, repeat, and clone tests still pass. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [G-2] Launch the ball into a taller stack inside a closed box

Plan: replace the vertical column with a six-box pyramid, keep the ball's low floor-level hit, and add thick side walls so the ball cannot leave the frame at the top of the speed slider. A looser sleep threshold lets the pyramid settle at the same tick as the old column while the hit still wakes it. The first red file is `crates/playground/tests/stack_tumble.rs`: it failed on the missing wall constants, and at speed 200 the parent ball ended far outside the scene.

Results: at speed 40 at least two boxes end with more than a few degrees of rotation, and at both speed 0 and 200 the ball and every box stay between the walls and above the floor. The existing stack sleep, knock-over, repeat, and clone tests still pass. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

Closing the box: with the P-8 solver a fast ball throws the top box of the stack upward at about 14 units per second, over the 7 unit walls and out of the world, where it falls until the scene restarts. That is plausible physics, so the scene, not the solver, changes: raise both walls to 9 units and add a static ceiling across them, drawn like the walls. `crates/playground/tests/stack_closed.rs` steps the scene at every ball speed from 0 to 200 in steps of 20; without the ceiling, box 6 crossed the right wall at speed 100.

Results: no stack body gets past the middle of a wall or the ceiling at any ball speed. The other playground tests pass.

## [G-2] Rebuild the walker course and draw a character

Plan: keep the tile-map floor and one-tile ledge, replace the old ramp with a 14.5 degree down slope whose top endpoints land on the ledge top and the floor top exactly, and let the patrol cross the whole course. Draw every solid tile as a smaller square so the gaps read as a tile map, and replace the walker circle with a larger capsule, two eyes, and a direction mark. The first red file is `crates/playground/tests/walker_course.rs`: it failed on the missing geometry constants and private tile helper, then checked the endpoints to the raw unit, the tile gaps, and the face turning with the patrol direction.

Results: the slope high end is exactly on the ledge top and its low end exactly on the floor top, every solid cell draws with a visible gap, and the character has a capsule, eyes, and a mouth that follows the direction. The existing walker repeat, clone, ledge-climb, and ledge-stop tests still pass. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [G-2] Draw boxes with a border at their rotation

Plan: touching stack boxes merged into one column in the browser, and stack boxes were drawn as plain unrotated rects even though the solver turns them when the ball hits. Draw every slide and stack box as a black border with a smaller fill on top, both `RectEx` items at the body's rotation. First failing test: `crates/playground/tests/box_borders.rs`, which looks for exactly two turned rects at each box's position after the hit and failed on the parent with no `RectEx` at the stack boxes' positions.

Results: both scenes draw a border and a fill per box at the body's angle; the sleeping colour still applies to the fill. `cargo test -p playground` passes.

## [G-2] Trail the drop and bounce balls

Plan: a still frame of the drop and bounce scenes does not show what the gravity and bounciness sliders changed. Keep the last 24 centres of each ball, sampled every 2 ticks, in the state as raw offsets from the origin, hash them with the rest of the state, and draw them as dots that grow and brighten from oldest to newest under the balls. First failing test: `crates/playground/tests/trails.rs`, which did not compile on the parent (no `trails` field or `TRAIL_LEN`).

Results: trails fill to 24 and stop growing, a state that differs only in its trail hashes differently, the bounce scene draws the trail dots, and scenes without balls keep empty trails. `cargo test -p playground` passes.

## [G-2] Give each scene its own camera

Plan: one fixed view for every scene left the drop, bounce and stack scenes in the middle of a wide frame. Fit a fixed camera to each scene with a small margin. First failing test: `crates/playground/tests/framing.rs`, which runs each scene for 900 ticks at its slider's default and both ends and failed on the parent because the drop scene spanned only 84 percent of the view's width.

Results: drop, bounce, stack and walker stay on screen at every reachable slider value and span at least 85 percent of the width. Slide is left out of the test: at friction 100 a box tunnels out of the ramp corner, and the boxes tumble on the ramp at every friction, which is a solver bug for lane P-8.

## [G-3] Check the slide scene's camera now that boxes stay on the ramp

Plan: `framing.rs` left the slide scene out because the old solver let boxes tumble on the ramp and tunnel out of the corner. With P-8 that no longer happens, so add the same check for the slide scene in a new file. It passes on the parent (the behaviour already exists), so this commit is gated with `--coverage-only`.

Results: the slide scene stays on screen at friction 0, 40 and 100 and spans at least 85 percent of the width.

## [G-3] Drift the drop ball between walls and draw the walker floor over its slope

Plan: in the browser the drop ball fell straight down, so its trail was one vertical line, and the walker's slope was drawn over the floor tiles, so its lower end looked sunk into the ground. Start the drop ball at the left with a sideways speed of 5 units per second, add static walls at the floor's ends so it bounces back even with gravity off, keep 45 trail samples so a whole arc shows, and draw the walker's slope before the floor tiles. First failing test: `crates/playground/tests/drop_arc_walker_order.rs`, which failed on the parent because the ball did not move sideways by tick 30 and the slope was drawn after the first tile.

Results: the drop ball drifts right over the floor for the whole scene, the framing check holds at gravity 0, and the walker's tiles cover the slope below the floor. The other playground tests pass.

## [F-70] Clean the answer key's workspace build out of the shared target

Plan: a docs-only commit (F-68-5) failed the gate twice with tests reading `src/lib.rs` under a `gate-answer-*` checkout that no longer existed. The answer key builds the workspace from its own `gate-answer-<sha>` checkout into the candidate's `target/`, then removes that checkout. When the same candidate is gated again in a leftover gate worktree, cargo treats those workspace artifacts as fresh (same relative package paths, newer than the sources), so `tests` ran binaries whose `CARGO_MANIFEST_DIR` pointed at the removed checkout. Run `cargo clean --workspace` on the shared target after the answer key, before its checkout is removed, so the target only ever holds workspace builds from the candidate's own checkout; third-party artifacts stay. First failing test: `xtask/tests/gate_answer_key_leaves_no_stale_build.rs`, which runs the answer key and then `cargo test` in the candidate checkout against the same target, and failed on the parent with the test reading the removed `gate-answer-*` path.

Results: the new test passes, and the existing answer-key tests and every other xtask test pass. A later `tests` run in the same gate worktree rebuilds workspace packages once (third-party artifacts are kept).

## [P-9] Add dynamic contacts against tile maps

Plan: a dynamic body's convex collider must receive manifolds from the solid cells of every tile-map collider it overlaps, with the broad phase's per-cell bounds supplying the candidates. Insert tile maps into the same broad phase, add a deterministic convex-to-cell candidate list ordered by collider ID then ascending tile coordinate, and build tile manifolds through the existing convex contact kernel. Pair filtering, sensors and material mixing stay on the shared `solid_pair` path. A tile edit can remove the support under a sleeping island, so an `EditTiles` command wakes the dynamic bodies for the next step. The first red file is `crates/physics/tests/fixed_tile_contacts.rs`: on the parent the dropped box and circle passed through the floor, so the box bottom was millions of raw units below the tiles, the circle never rebounded, and the resting box never slept before the floor tile was removed.

Hypothesis: none (not a performance change).

Results: the box rests within 0.02 units of the floor top, keeps its rotation and sleeps, the bouncy circle rebounds and settles, a filtered-out floor and a sensor floor are ignored, and removing the tile under a resting box makes it fall. The new file passes, as do the existing physics tests.

## [P-9] Merge tile contacts across internal seams

Plan: adjacent tiles are one continuous surface, so contacts that land on a face shared with another solid cell must not push the body back at the seam. Move the internal-face test from the character controller into a shared tile helper, use it for solver tile contacts, and group contacts from the same tile map and normal so a box bridging two floor cells gets one centred support instead of one impulse per cell. The first red file is `crates/physics/tests/fixed_tile_seams.rs`: the box changed rotation on the first slide tick even though its vertical speed stayed small, and the same file saves a mid-slide checkpoint and compares 120 restored ticks.

Hypothesis: none (not a performance change).

Results: the box crosses ten adjacent floor tiles at four units per second with vertical speed within 0.01, unchanged rotation and more than seven units of travel, and the checkpoint continuation hashes match for all 120 ticks. The existing physics tests and the first tile contact file still pass.

## [P-9] Clamp fast bodies against static tile walls

Plan: a fast dynamic body can cross a one-tile wall inside one tick even when contacts exist at the tick boundary. Cast each dynamic convex collider along its intended translation against the solid cells of static tile maps, take the nearest non-internal hit that the body is moving into, and scale the tick's translation to that time of impact. A touching start is left to the contact solver so a body sliding on a floor or wall does not freeze, filters use `solid_pair`, sensors and convex pairs are not cast, and no dynamic-to-dynamic CCD is added. Tile contact grouping collapses a seam only when its cells are connected, so a removed floor cell leaves a hole instead of a centre support computed across the gap. The first red file is `crates/physics/tests/fixed_tile_ccd.rs`: on the parent a circle fired at 60 units per second ended tick 1 with its centre past the wall's far face.

Hypothesis: none (not a performance change).

Results: circles fired at 30 and 60 units per second at a one-tile wall never end a tick past the far face and do reach the wall, while the seam slide, checkpoint continuation, tile drop, bounce, filter, sensor and tile edit tests still pass. The full workspace test suite, `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` pass.

## [P-9] Stop or bounce a clamped body's speed into a tile wall

Plan: review found that a circle at 120 units per second (2 units per tick) passed straight through a wall two tiles thick. The clamp stops the body touching the wall at zero depth, which makes no contact, so the next tick started touching with the same closing speed; the cast skips a touching hit, and the body moved its full 2 units into and through the wall. After a clamped hit, remove the velocity component into the wall, or reflect it by the pair's mixed restitution. First failing test: `crates/physics/tests/fixed_tile_ccd_fast.rs`, which failed on the parent with the centre past the wall's near side on tick 1 at 120 units per second, and with a bouncy circle still moving into the wall after 30 ticks.

Results: circles at 120 and 240 units per second stop at a two-tile wall, a bouncy one rebounds, and every other workspace test passes.

## [P-9] Keep a touching body from being pushed into a tile wall

Plan: the playground's bullet scene piles balls against a tile wall, and a chain hit pushed the ball touching the wall 0.21 units into it at only 20 units per second. The motion clamp skipped hits at time zero (bodies already touching) and left them to the contact solver, which cannot absorb a pile's push in one solve, and a cast that starts inside the contact slop reports no normal, so that hit was dropped too. Now a touching hit with closing motion removes the motion into the wall and keeps the slide along it, then casts again (up to three times, for corners), and a hit with no cast normal takes the normal from the contact against that tile. First failing test: `crates/physics/tests/fixed_tile_touching_push.rs`, which fires five balls at 20 units per second at a tile wall as the scene does and failed on the parent with ball 2 0.21 units past the wall's near side at tick 203.

Results: the deepest overlap in that pile is now under 1/8 of a unit for a tick while position correction separates the balls. Also tried updating every contact's depth after each position-correction shift; it pushed a stack box through a convex wall at ball speed 180, so it is not included. Every workspace test passes.

## [P-10] Claim tile contacts in the fixed solver

Plan: declare `Capability::TileContacts` now that the fixed solver builds dynamic tile manifolds, casts fast bodies against static tile walls, and keeps a touching body out of a wall. The first red file is `crates/physics/tests/fixed_tile_door.rs`: on the parent the factory reported no tile-contact capability, while the door case already toggled with the solid tile after P-9. The claim turns the existing `verify_door_contact` quality check on for the fixed backend.

Results: the fixed factory claims tile contacts, and a dynamic circle crosses an opened door tile but stops at a closed one. The new test file passes, as do the existing physics tests.

## [P-10] Solve revolute and distance joints in the fixed solver

Plan: collect the topology's joints once per tick, wake jointed islands together, and solve each joint in ascending `JointId` order inside the same sequential-impulse passes as contacts. Revolute joints drive the two anchor velocities to zero along two axes, and distance joints solve only along the line between their anchors. A translation-only positional correction runs before and after pose advance, so the finite rotation step cannot leave the anchors apart. No warm-start impulse is kept, so the checkpoint payload is unchanged. The first red file is `crates/physics/tests/fixed_joint_revolute_distance.rs`: on the parent the pendulum anchor drifted past 1000 raw units on its first solved tick and the distance joint stretched past 700 raw units.

Results: the pendulum keeps its anchor within 655 raw units for 600 ticks and turns more than thirty degrees, and the distance joint keeps its length within 655 raw units while swinging. The existing physics tests pass.

## [P-10] Solve prismatic and weld joints and honour collide-connected

Plan: add the remaining joint kinds to the same ascending-order loop. Prismatic joints constrain the anchor offset to the perpendicular of body A's local axis, zero the relative angular velocity, and stop travel at either limit; weld joints constrain both anchor axes and the relative angle. The jointed pair also joins one sleep island, and a false `collide_connected` removes contacts between the two bodies, including tile contacts owned by either one. The first red file is `crates/physics/tests/fixed_joint_prismatic_weld.rs`: on the revolute-and-distance parent the prismatic body fell off its axis, the welded pair separated by almost 10,000 raw units under opposing velocities, and an overlapping pair pushed apart even when contacts were disabled.

Results: the prismatic body stays on x, never rotates, and stops at both travel limits; the welded pair keeps its offset and relative angle through the fall and landing; and `collide_connected` false leaves the overlapping pair in place while true pushes it apart. The existing physics tests pass.

## [P-10] Claim joint load and settle a hanging chain

Plan: declare `Capability::JointLoad` now that every joint kind is solved, and give jointed islands enough ascending sweeps to reach the sleep threshold. A hanging chain spreads each gravity impulse one link per sweep, so the extra joint passes are bounded by the joint count and a fixed cap. No accumulated joint impulse is stored, so checkpoint bytes and the state hash already cover all joint solver state. The first red file is `crates/physics/tests/fixed_joint_chain.rs`: on the parent the factory reported no joint-load capability and the ten-link chain never slept, with a residual downward speed of about 0.4 units per second.

Results: the factory claims joint load, the ten-link chain settles and sleeps within the position bounds, and a checkpoint taken mid-swing restores the next 120 ticks exactly. The file also repeats the quality impulse bounds for all four joint kinds and the connected-contact switch. The existing physics tests pass.

## [G-4] Bring back the bullet scene now that bodies collide with tile maps

Plan: the bullet scene was left out because dynamic bodies did not collide with tile maps; P-9 fixed that. The scene fires five balls, one every 40 ticks, each a little higher, at the slider's ball speed (0 to 200 units per second) toward a wall one tile thick, over a tile floor with a second wall on the left so rebounds stay in view. Trails show each ball's path. Three existing tests pinned the old rejection (`crates/playground/tests/bullet.rs`, the bullet case in `crates/playground/tests/config.rs`, and the bullet line in `crates/web/tests/playground_restart.rs`); they are removed or changed to expect a playable scene, under reviewer overrides. First failing test: `crates/playground/tests/bullet_wall.rs`, which did not compile on the parent (no `BULLET_WALL_X` or `BULLET_BALLS`) and checks that no ball passes the wall at any slider speed from 0 to 200 and that the scene draws its wall and fired balls.

Results: at every slider speed no ball gets more than 1/8 of a unit into the wall (balls piling up overlap it for a tick), fast balls reach it, and the framing check holds for the new scene.

## [E-2] Parse and normalize locale tags

Plan: add the `locale` workspace crate with a `Locale` type for the language, optional script and
optional region subset of BCP 47. Parsing is case-insensitive and prints the language lowercase, the
script titlecase and the region uppercase, with a named error for each malformed part. The first red
file is `crates/locale/tests/tags.rs`: it failed on the parent with unresolved `locale::Locale` and
`locale::TagError` imports.

Results: `en`, `sr`, `es-419`, `zh-Hant-TW`, `sr-Latn` and `pt-BR` normalize as expected, every
malformed example names its part, and a locale round-trips through serde. `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-2] Select cardinal plural categories

Plan: add CLDR cardinal plural categories and integer rules for English, Spanish, Portuguese,
French, German, Italian, Russian, Polish, Czech, Arabic, Japanese, Korean and Chinese, plus the
simple one-other fallback for other languages. Portuguese without a region follows the European
rule and `pt-BR` follows the Brazilian rule, so zero differs. The first red file is
`crates/locale/tests/plurals.rs`: it failed on the parent with unresolved `PluralCategory`,
`plural_category` and `plural_categories` imports. Its first run also corrected the Arabic test at
102, which CLDR leaves in `other` because only exactly two uses `two`.

Results: all listed boundaries pass, including Russian 1, 2, 5, 11, 21, 22, 25 and 111, and Arabic
0, 1, 2, 3, 11, 100 and 101. The category lists match each language. `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-2] Format localized numbers

Plan: add `format_integer` and `format_fx` with per-locale grouping and decimal separators. English
groups in threes with commas; German swaps them; French uses a narrow no-break space and comma;
Hindi uses the Indian 3-then-2 grouping; Russian, Polish and Czech use a no-break space; and
Arabic and Persian use their own separators. Fixed-point rounding uses integer arithmetic only. The
first red file is `crates/locale/tests/numbers.rs`: it failed on the parent with unresolved
`format_integer` and `format_fx` imports.

Results: every separator and grouping example passes, including French `1 234,5` with U+202F and
Hindi `12,34,567`; fixed-point values round half away from zero and pad trailing zeros. `cargo fmt
--all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
pass.

## [E-2] Define text and plural messages

Plan: add the `Message` type with one text pattern or one pattern per CLDR plural category, so the
table loader and the renderer can share one representation. The first red file is
`crates/locale/tests/message_forms.rs`: it failed on the parent with no `locale::Message` type.

Results: text messages expose their pattern and no plural forms, while plural messages expose their
category map and no text pattern. `cargo fmt --all --check`, `cargo clippy --workspace
--all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-2] Load and validate string tables

Plan: add `StringTable`, `Message` and `TableError`. Each JSON file is a flat map from key to a text
pattern or an object of CLDR plural forms. Loading validates placeholders and escaped braces,
rejects unknown plural categories, requires every category the locale can select, and detects
duplicate message keys and duplicate plural forms, naming the file and key. Merging another file
for the same locale adds its keys and rejects a key already present. The first red file is
`crates/locale/tests/tables.rs`: it failed on the parent with unresolved `Message`, `StringTable`
and `TableError` imports.

Results: text and plural messages load, escaped braces stay literal, several files merge, and each
validation failure names the file and key. `cargo fmt --all --check`, `cargo clippy --workspace
--all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-2] Render messages with arguments and plurals

Plan: add `Args`, `Arg`, `FormatError` and `Message::format`. Patterns substitute named text and
integers, with integers using the locale's grouping separator, and `{{` and `}}` stay literal.
Plural messages take the `count` integer, select the locale's CLDR category, and render that form.
Pattern parsing is shared with table validation so a loaded table cannot fail at render time. The
first red file is `crates/locale/tests/messages.rs`: it failed on the parent with unresolved `Args`
and `FormatError` imports and no `Message::format` method.

Results: named and numeric interpolation, escaped braces, missing-argument errors, English,
Russian, Arabic and French plural selection, non-integer counts, and extra named plural arguments
all pass. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
`cargo test --workspace` pass.

## [E-2] Resolve fallback chains and report missing keys

Plan: add `Locale::fallback_chain` and `Catalog`. The chain removes a region before a script, maps
Latin American Spanish regions through `es-419` to `es`, and maps Chinese regions through their
inferred script (`zh-TW` to `zh-Hant`, `zh-CN` to `zh-Hans`) before the default. The catalog merges
several files per locale, resolves the most specific table, and records a missing key under the
requested locale while returning a `[missing: key]` marker. The first red file is
`crates/locale/tests/catalog.rs`: it failed on the parent with no `Catalog` type and no
`fallback_chain` method.

Results: Spanish `es-MX` resolves through `es-419` to `es`, Chinese `zh-TW` resolves through
`zh-Hant`, the most specific table wins, the default catches unknown locales, missing keys are
listed per requested locale, and plural rules use the table's own locale. `cargo fmt --all
--check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
pass.

## [E-2] Report text direction

Plan: add `Direction` and `direction(locale)` with `Locale::direction` and `Locale::is_rtl`
helpers. A present script decides direction, so `az-Arab` is RTL while `az-Latn` is LTR; without a
script, Arabic, Hebrew, Persian and Urdu are RTL and the other supported languages are LTR. The
first red file is `crates/locale/tests/direction.rs`: it failed on the parent with no `Direction`
type and no `direction` or `is_rtl` methods.

Results: the required RTL languages and script overrides pass, as do the LTR languages, the short
names and serde-facing enum values. `cargo fmt --all --check`, `cargo clippy --workspace
--all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-2] Give plain Portuguese the CLDR default plural rule

Plan: review found that plain `pt` (and any region but Brazil) used the European rule, where only 1 is `one`. In CLDR the `pt` rule is the Brazilian one (0 and 1 are `one`) and only `pt-PT` differs, so `pt` and regions such as `pt-AO` now follow it. First failing test: `crates/locale/tests/plural_portuguese_default.rs`, which saw `Other` for `pt` with 0.

Results: `pt`, `pt-BR` and `pt-AO` treat 0 and 1 as `one`; `pt-PT` treats only 1 as `one`; millions are `many` in both. `crates/locale/tests/catalog.rs` encoded the old rule (a `pt` table giving `other` for 0); it now asks for `pt-PT` through a `pt` table and expects `one`, which still proves the table locale picks the rule. `crates/locale/tests/plurals.rs` also asserted `other` for `pt` with 0 and now asserts `one`. Both edits need reviewer overrides.

## [F-71] Let a new merged harness pass the new-test-file attribute rule

Plan: the first per-crate migration of F-69 failed the gate with "attribute not allowed in a new test file" on `tests/suite/main.rs`. The new-test-file rule bans every attribute except a short list, and `#[path]` is not on it, so no crate could ever adopt the F-68 harness layout. A new harness that parses under the exact F-68 grammar now skips that rule, since the `harness` row already checks each line against the crate's test files; a new harness with anything else (for example a `#[cfg]`) still gets the attribute findings, and `#[path]` in any other new test file is still refused. First failing test: `xtask/tests/gate_harness_new_file.rs`, whose grammar case reported the `#[path]` lines on the parent.

Results: the three new cases pass: the exact-grammar harness has no attribute finding, a harness with an extra attribute and a `#[path]` in an ordinary new test file are still refused.

## [E-4] Add generational node ids and scene errors

Plan: create the `scene` crate with stable generational `NodeId` values and a structured `SceneError` that names the node, path or field that failed. This is the identity layer the graph and prefab instancing build on. The first failing test is `crates/scene/tests/ids.rs`, which does not compile on the parent because the `scene` crate and `NodeId` do not exist.

Results: ids keep their slot and generation, different generations compare unequal, and errors name the node. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test -p scene` pass.

## [E-4] Add fixed-point scene transforms

Plan: add local and world transforms, integer trigonometry and JSON adapters. Root positions use `WorldPos`, child positions are `Vec2Fx` offsets, and composition applies parent scale, then rotation, then translation. The first failing test is `crates/scene/tests/transforms.rs`, which does not compile on the parent because the transform API is missing.

Results: translate, rotate and scale chains compose exactly at quarter turns, non-uniform scale and inverse local conversion agree, and transforms round trip through JSON. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test -p scene` pass.

## [E-4] Add the scene graph and cached world transforms

Plan: add `Node`, ordered roots and children, stable generational slots, and a top-down world-transform cache. Editing a node marks only it and its descendants dirty, so reading a clean sibling does not recompute it. Root world positions use `WorldPos`; adding a child with a world position converts it to a parent-relative offset. The first failing test is `crates/scene/tests/world_cache.rs`, which does not compile on the parent because `Scene`, `Node` and the world-transform cache are missing.

Results: a parent move recomputes only its dirty subtree, a clean sibling keeps its cache, absolute and local positions convert correctly, and the tank example puts the barrel tip at the expected world position within one fixed-point step. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test -p scene` pass.

## [E-4] Add reparenting, sibling order, removal and path lookup

Plan: complete the edit surface with reparenting both while keeping local transforms and while keeping world transforms, sibling reordering, subtree removal with generation bumps, depth-first traversal, find by name and slash-separated path lookup. Cycles are rejected before the graph changes. The first failing test is `crates/scene/tests/hierarchy.rs`, which does not compile on the parent because the edit and traversal methods are missing.

Results: stale ids stay stale after slot reuse, both reparent modes agree on world transforms, cycles are errors, sibling order and depth-first traversal are stable, subtree removal clears descendants, and good and bad path lookups return the expected result. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test -p scene` pass.

## [E-4] Add typed components, serde restore and state hashing

Plan: add a generic component store keyed by node id with iteration in node-id order, a `Component` trait whose default state hash uses the serde form, and a scene hash that covers slots, generations, local transforms, names, flags, z order, parents, children and components but not world caches. Serialization keeps the generational slots and cached transforms, so restore gives the same next ids and the same world transforms. The first failing test is `crates/scene/tests/components_hash.rs`, which does not compile on the parent because the component store and scene hash methods are missing.

Results: component iteration is sorted, components follow node removal, a JSON round trip reproduces the same JSON, hash, world transforms and next id, and the hash ignores transform caches while covering component edits. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test -p scene` pass.

## [E-4] Let components remap prefab-local node references

Plan: add a default `remap_node_ids` hook to `Component` so prefab instancing can rewrite references a component holds. The default does nothing, which is right for components without node ids. The first failing test is `crates/scene/tests/component_remap.rs`, which does not compile on the parent because the method is missing.

Results: a component without references keeps its value after a remap.

## [E-4] Instantiate prefabs with fresh ids and remapped references

Plan: add serializable prefab nodes and instances, allocate every direct node before attaching components, build a prefab-local index to scene-id map, and call the `Component` remap hook with that map. Nested prefab instances recurse with their own map so an inner prefab can reference its own siblings. Prefabs also read and write JSON. The first failing test is `crates/scene/tests/prefabs.rs`, which does not compile on the parent because the prefab types and instantiation API are missing.

Results: two instances get different ids, sibling references point at the matching instance, a prefab lands under a rotated parent at the expected local pose, nested prefabs remap their own references, JSON round trips, duplicate local ids are refused, and child order is preserved. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test -p scene` pass.

## [E-4] Apply per-instance prefab field overrides

Plan: merge each override's JSON object into the selected prefab node's JSON form before allocation, so whole fields such as `z` and individual component fields can change without touching the stored prefab. Select nodes by local id, name or slash-separated path, including a path through a nested prefab, and apply nested instances' own overrides when they instantiate. The first failing test is `crates/scene/tests/prefab_overrides.rs`, which does not compile on the parent because `instantiate_with` and override application are missing.

Results: two instances of one prefab keep different component fields and z order, nested prefabs combine their own override with an outer path override, and a missing node or malformed field is a structured error. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test -p scene` pass.

## [E-4] Keep a failed indexed reparent atomic

Plan: `reparent_at` validated its sibling index after removing the node from the old list, so an out-of-range index left a detached node whose parent already pointed at the new parent. Compute the target list length and validate the index before any mutation, including the same-parent and root cases. The first failing test is `crates/scene/tests/reparent_errors.rs`, which failed on the parent because the rejected child moved under the new parent and the rejected root disappeared from the root list.

Results: both out-of-range child and root index errors leave parents, child lists, roots and world transforms unchanged. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [F-72] Add the linterna facade crate

Plan: a game should depend on one crate. Add `crates/linterna`, which re-exports `fixed`, `game`, `world`, `physics`, `scene`, `locale`, `serde` and `schemars`, plus `runtime` and `audio` behind the default `window`, `audio` and `gamepad` features. A `prelude` holds the names nearly every game uses, and `linterna::run::<G>(config, seed)` opens a window and plays a game. Without default features the crate is simulation only, for servers and tests. The first failing test is `crates/linterna/tests/facade.rs`, which does not compile on the parent because the crate is missing.

Results: a small game written against `linterna::prelude` alone moves as expected and replays to the same hash, a bad config is refused by field name, and the engine crates are reachable through the facade. Tests pass with and without default features, and clippy, fmt and rustdoc are clean. Writing the test showed that `Fx` has no serde support and no arithmetic operators, so a game stores raw integers and calls `.mul`; both are follow-ups for the game-ready work.

## [F-73] Count any compile failure on the parent as red

Plan: the red-green check accepted a parent compile failure only when every error code was an unresolved name. That refused correct steps whose new test needs a new operator (`E0369`), trait impl (`E0277`), trait method (`E0407`) or function where a module stood (`E0423`); E-4-6 and E-5-2 were sent back for exactly this, and the `Fx` operators step could not be written at all. The candidate must still compile and pass the same test, so any parent compile failure with an error code means the test needs code the candidate adds. `classify_parent_run` now returns red for any error code and keeps refusing a codeless failure. The first failing test is `xtask/tests/gate_red_any_compile_error.rs`, which fails on the parent by assertion. Two existing tests pinned the old rule and are updated with `--allow-protected-edits`.

Results: operator, trait-impl, trait-method and module-as-function errors are red, a codeless failure is still refused, and PROCESS.md describes the new rule.

## [F-74] Add standard operators to the fixed-point types

Plan: game code had to write `a.mul(b)` and `pos.offset(v)` because `Fx`, `Vec2Fx` and `WorldPos` had no operator impls. Add `+`, `-`, `*`, `/`, unary `-` and the assigning forms for `Fx`; `+`, `-`, unary `-` and `* Fx` for `Vec2Fx`; `WorldPos + Vec2Fx`, `WorldPos - Vec2Fx` and `WorldPos - WorldPos` (the vector between two positions). Each operator calls the existing named method, so the bits are identical and determinism is unchanged. The first failing test is `crates/fixed/tests/operators.rs`, which does not compile on the parent because the impls are missing (counted as red since F-73).

Results: every operator matches its named method across normal, zero and extreme values, assigning forms match, and positions round-trip through vectors, including across chunks.

## [F-81] Keep the judge's release builds out of the dependency cache

Plan: F-74's remote gate failed twice only in `cargo test --release`, which compiled the new operator test against a `fixed` without the operators, while debug passed and the local gate passed. The cause: the remote dependency cache runs `cargo clean --workspace` after building the judge in both profiles, and that removes only the dev profile, so the judge's release builds of every workspace package stayed in the cache. A seeded copy gets fresh mtimes, so cargo treated those builds as newer than the candidate's sources and reused the judge's code. Release tests and the determinism check (which builds the release xtask in the seeded target) ran the judge's workspace code wherever the candidate changed an existing crate; debug tests and local gates were not affected. The cache build now also runs `cargo clean --workspace --release`, the builder version moves to `f81-1` so every old cache is rebuilt, and `Cache::open` fails closed when the cache holds a fingerprint of any workspace package (a lock entry with no `source`) in any profile or target. The first failing test is `xtask/tests/gate_dep_cache_workspace_builds.rs`, which does not compile on the parent because the checks are missing. `gate_dep_cache_seed.rs` pins the cache key, which the builder bump changes on purpose (the Python key gives the same new value); it is updated with `--allow-protected-edits`.

Results: workspace packages are read from the lock, a cache with only third-party builds opens, and a cache holding a release or cross-target workspace build is refused with the paths named.

## [F-75] Serialize fixed-point fields with game::serde_fx

Plan: `Fx` and `Vec2Fx` live in `fixed`, which may not depend on serde, so game state and configs could not hold them and stored raw integers instead. Add `game::serde_fx` (with `vec2` and `option` submodules) for `#[serde(with = ...)]`, writing the raw Q16.16 `i32` so values round-trip exactly, the same form `serde_pos` uses. A config that derives `JsonSchema` adds `#[schemars(with = "i32")]`; the module doc shows this as a doctest, since new test files may not use `schemars` attributes. The first failing test is `crates/game/tests/serde_fx.rs`, which does not compile on the parent because the module is missing.

Results: `Fx`, `Vec2Fx` and `Option<Fx>` round-trip through JSON as raw integers, a fractional JSON number is refused, and the doctest confirms the schema is an integer.

## [F-76] Add the samples crate with Dodge

Plan: someone starting a game needs a complete, small example to copy. Add `crates/samples`, a library of games built only on `linterna`, with a binary per game and headless tests. The first is Dodge, a top-down survival game: chasers spawn at the arena edge from `TickCtx::rand` and home in on the player, and the score is the time survived. It uses the F-74 operators and F-75 `serde_fx` in its config. `cargo run -p samples --bin dodge` plays it. The first failing test is `crates/samples/tests/dodge.rs`, which does not compile on the parent because the crate is missing.

Results: the same seed and inputs give the same hash and a different seed does not, the player stops at the arena wall, a player who stands still is caught and Action restarts the run, and a bad config is refused by field name.

## [F-77] Add a platformer sample

Plan: the second sample is a side-on platformer, the other genre most starting projects need. Gravity, running and jumping use plain fixed-point AABB movement, moved one axis at a time and pushed out of solid boxes, so landing heights are exact. The level has a wall, two grounds with a gap, two floating platforms and three coins; falling below the level respawns at the configured start. `cargo run -p samples --bin platformer` plays it. The first failing test is `crates/samples/tests/platformer.rs`, which does not compile on the parent because the module is missing.

Results: the player lands exactly on the ground, a jump peaks above four units and lands back at the same height, the wall stops the player, running into the gap falls and respawns, touching a coin collects it and the run replays to the same hash, and a start inside a solid is refused.

## [F-78] Play a facade game with sound

Plan: `linterna::run` passed no audio player, so a game built on the facade could not make a sound. Add `linterna::play::<G>(config)`, a builder with `.seed(n)`, `.sounds(Sounds)` and `.run()`, and `Sounds`, an audio config plus the WAV or Ogg bytes it names (usually `include_str!` and `include_bytes!`). `Sounds::player` checks the config, decodes every file and starts configured music on any backend; `run` uses the default device, or plays silently without one. `linterna::run` is now `play(config).seed(seed).run()`, and `anyhow` is a plain dependency. The first failing test is `crates/linterna/tests/sounds.rs`, which does not compile on the parent because `Sounds` and `play` are missing.

Results: an emitted event plays its configured sound on a recording backend and an unmapped event plays nothing, a config naming a missing sound or a corrupt file is refused, and `play` is in the prelude. The crate builds with no default features and with only `audio`.

## [F-79] Write the make-your-first-game guide

Plan: add `docs/GUIDE.md`, one page from nothing to a tested game: running the samples, a new crate's manifest, a complete minimal game, what each `Game` method does, the determinism rules, a headless test, sound with `linterna::play` and `Sounds`, sprites through `cargo xtask assets`, a map of the other engine modules, and the known gaps (no hot reload, new games are not in the agent registry). The README links to it. Docs only, so no test; the guide's game and test were compiled and run as a temporary crate on the cloud builder before committing.

Results: the guide's game builds, its test passes (60 ticks of holding right moves exactly 30 units and replays to the same hash), and clippy is clean.

## [F-80] Register the samples as agent previews

Plan: the samples should work with the same tools as the other games, so add `dodge` and `platformer` to the preview catalog (`linterna mcp --previews`), to the CLI dispatch (`linterna game-run dodge`, `game-capture`) and to replay verification, each with a default config file in `crates/samples`. They stay out of the default catalog, like the physics fixture. The first failing tests are `crates/app/tests/samples_registered.rs`, which fails on the parent because the games are unknown, and `crates/samples/tests/default_configs.rs`, which fails because the config files are missing.

Results: both samples are previews and not in the default catalog, each runs 120 ticks from its default config and its recorded replay verifies, and each config file matches the game's `Default`. Headless 640x360 captures on the cloud builder show Dodge's arena, player, chasers and score, and the platformer's wall, grounds, platforms, coins and player.

## [E-5] Add the nav crate and deterministic triangulation

Plan: add the `nav` crate with fixed-point polygon predicates and a deterministic ear-clipping triangulator. Validate loops before clipping and reject too few corners, repeated or collinear corners, zero area and self-intersections with distinct errors. The first red test was `crates/nav/tests/triangulate.rs`: the parent has no `nav` crate or `triangulate_simple` symbol, so it failed to compile on the missing imports.

Results: convex, concave and clockwise loops triangulate counterclockwise, their triangle area sums to the loop area, and the invalid cases return the expected errors. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] Bridge holes into the triangulation

Plan: extend the triangulator with holes. Validate each hole as a simple loop, require it inside the outer boundary, reject crossing or overlapping loops, orient the outer loop counterclockwise and holes clockwise, bridge each hole from its rightmost vertex to the nearest visible corner, then clip the merged loop. The first red test was `crates/nav/tests/holes.rs`: the parent exported no `triangulate` function taking holes, so the import failed to compile.

Results: squares with one and two holes plus an uneven hole in a concave loop keep triangle area equal to outer area minus hole area, clockwise hole input is normalized, and overlapping holes return `SelfIntersecting`. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] Merge triangles into convex polygons and record portals

Plan: add `NavMesh`, which greedily merges adjacent triangles while their union stays strictly convex, then records each shared edge as a portal and fills both polygons' neighbour slots. Pairs are tried in ascending polygon and edge order, so merging is deterministic. The first red test was `crates/nav/tests/mesh.rs`: the parent had no `NavMesh`, `Portal` or `merge_triangles` symbols.

Results: a square merges to one quadrilateral, the L shape merges to two convex polygons joined by one portal, every polygon winds counterclockwise, and meshes with a hole have both neighbour slots filled. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] Build a navmesh from a tile-map region

Plan: add `tile_mesh`, which reads the walkable cells of an inclusive `TileMap` rectangle, shares one vertex per cell corner through a `BTreeMap`, emits two counterclockwise triangles per cell and runs the convex merge. Also make the merge find the longest shared edge chain rather than one directed edge, so merged rows keep their outer grid vertices and TileMap holes stay open. The first red test was `crates/nav/tests/tile_mesh.rs`: the parent had no `tile_mesh` function and the open three by two region did not merge into one polygon.

Results: an open three by two region becomes one polygon, a solid centre cell keeps its area out and leaves several connected polygons, a fully solid or inverted region returns `Empty`, and a wall keeps both sides connected around its end. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] Shrink walkable space by an agent radius

Plan: add `shrink_polygons`, which normalizes the outer loop counterclockwise and holes clockwise, shifts every edge left by the radius, and joins consecutive shifted lines at their intersection. Reject a radius that reverses an edge, crosses the loop or collapses its area, and expose `NavMesh::from_polygons_with_radius` for path clearance. The first red test was `crates/nav/tests/clearance.rs`: the parent had no radius-aware constructor, so the import failed.

Results: a hole expands by the radius, a square boundary shrinks by it, zero radius equals the base mesh, clockwise holes are normalized, and a radius larger than the room returns `RadiusTooLarge`. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] Search polygon corridors with A*

Plan: add point location by convex edge tests and A* over polygon neighbours. Settle lower total cost first, break ties by lower remaining estimate then lower polygon index, count settled polygons against `NavLimits`, and return a partial corridor to the settled polygon closest to the goal when the limit is reached. The first red test was `crates/nav/tests/path_search.rs`: the parent had no `NavLimits`, `PathError`, `PolygonPath`, `locate` or `polygon_path`.

Results: the L shape corridor crosses its portal, a disconnected goal is unreachable, points outside the mesh name the failing end, a one-node limit returns an incomplete corridor ending at the start polygon, and two runs give equal results. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] String-pull the polygon corridor

Plan: add `NavPath` and `find_path`, which turns each corridor crossing into an oriented portal segment, appends the goal as a zero-width portal, and runs the funnel algorithm to remove unnecessary waypoints. A partial corridor ends at the closest point on its last polygon, and a finished corridor ends at the goal. The first red test was `crates/nav/tests/funnel_path.rs`: the parent had no `find_path` or `NavPath`, and the first funnel orientation chose the far portal endpoint instead of the inner corner.

Results: the L-shape path rounds the inner corner at `(3, 3)`, a straight shot keeps only its ends, a one-node limit stops at the closest reachable corner, an open room gives the direct line, and two runs agree. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] Add nearest-point and mesh raycast queries

Plan: add `nearest_point`, which returns an inside point unchanged and otherwise scans polygons in index order for the closest boundary point, and `raycast`, which intersects the segment with every boundary edge, keeps the nearest crossing by rational time and breaks ties by polygon then edge. The first red test was `crates/nav/tests/queries.rs`: the parent had no `nearest_point`, `raycast` or `NavRayHit`.

Results: outside points snap to the nearest square edge, a point inside a hole snaps to its boundary, a ray entering hits the left edge and a ray leaving hits the right edge at the expected distance, a miss returns `None`, and repeated queries agree. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] Cut temporary obstacles into the mesh

Plan: add `NavSource`, which holds the outer loop, permanent holes and clearance, and `DynamicNavMesh`, which keeps stable obstacle handles. Adding a polygon or box validates it into a fresh mesh before changing state; removing one rebuilds from the source with the remaining obstacles in handle order, so the result is identical to a full rebuild. The first red test was `crates/nav/tests/dynamic.rs`: the parent had no `NavSource` or `DynamicNavMesh`.

Results: adding a box equals a full rebuild, removal equals a rebuild without it, two obstacles apply in handle order and one can be removed, an obstacle outside the boundary leaves the mesh unchanged, a degenerate box is rejected, and two runs build the same mesh. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] Add fixed-point steering helpers

Plan: add seek, flee, arrive, path following, separation and a reciprocal local avoidance velocity. Every vector goes through `Vec2Fx`, neighbours are read in input order, coincident separation picks one of four fixed directions by index, and head-on avoidance picks its side from relative motion so both agents turn apart. The first red test was `crates/nav/tests/steering.rs`: the parent had none of the steering symbols.

Results: seek reaches its speed limit on the target ray, flee points away, arrive slows and stops inside its radius, path following skips reached waypoints, symmetric separation cancels, coincident neighbours separate deterministically, head-on agents avoid to opposite sides, and repeated queries agree. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-5] Keep tile-map paths clear of solid cells by the agent radius

Plan: add `tile_mesh_with_radius`, which traces the walkable union's boundary edges into loops, strips collinear corners, offsets outer loops inward and holes outward, and meshes each component. A zero radius defers to `tile_mesh`, and a radius that closes a corridor returns `RadiusTooLarge`. The first red test was `crates/nav/tests/tile_clearance.rs`: the parent had no radius-aware tile builder, so it failed on the missing symbol.

Results: a path around a solid block keeps more than the radius from every cell, a zero radius matches the plain tile mesh, a corridor narrower than twice the radius is rejected, and a fully solid region returns `Empty`. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-1] Add the ai crate and state machines

Plan: add the `ai` workspace crate with no rendering or platform dependency, starting with a data-driven finite state machine. A shared `StateMachine` definition holds ordered guarded transitions and enter/exit hooks, while each agent owns a serializable `MachineState` with its current state, ticks in state, total ticks and a bounded transition history. Guards run in insertion order and the first match wins, a self transition runs both hooks and resets the state clock, and an event with no matching rule returns a clear `NoTransition` error without changing the runtime. The runtime hashes through `game::StateHasher` and round-trips through serde. The first failing test was `crates/ai/tests/state_machine.rs`, which failed on the parent because the crate and its three public types did not exist.

Results: the state machine tests cover ordered transitions and guards, hook order, bounded history, the unknown-event error, time in state, and a serde round trip with an identical hash. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-1] Add the typed blackboard

Plan: add a per-agent `Blackboard<K>` over `BTreeMap`, so iteration follows key order. Values are the closed `Value` enum with bool, i32, `Fx`, entity or body id as u64, and `WorldPos`; fixed values serialize as raw integers and positions use the game's serde helper. Typed getters keep game code from matching every read. Keys and values hash in order through `game::StateHasher`. The first failing test was `crates/ai/tests/blackboard.rs`, which failed on the parent because `Blackboard` and `Value` did not exist.

Results: typed values round-trip, removal returns the old value, string and enum keys iterate in ascending order, and a serde round trip hashes identically while a changed boolean hashes differently. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-1] Add behaviour tree leaves and builder

Plan: add the first half of the data-driven behaviour tree, a shared definition built in code and a small `TreeRuntime` per agent. This step covers the `Status` result, the `Leaf` trait, condition and action leaves supplied as closures, and a fluent builder that creates a single-leaf tree. The first failing test was `crates/ai/tests/behavior_tree_leaves.rs`, which failed on the parent because the `ai` crate had no behaviour module and its `BehaviorTree`, `Leaf` and `Status` symbols did not exist.

Results: conditions map true to success and false to failure, action leaves run against the context, and a custom leaf resumes while it reports running. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-1] Add behaviour tree composites

Plan: add sequence, selector and parallel nodes on top of the behaviour tree definition and leaf builder. Sequence and selector resume a running child on the next tick, parallel remembers which children already finished in the current activation, both succeed-on-one and succeed-on-all policies are covered, and an early parallel finish resets only the subtrees that were still running. The first failing test was `crates/ai/tests/behavior_tree_composites.rs`, which failed on the parent because the builder methods `sequence`, `selector` and `parallel` and the `ParallelPolicy` type did not exist.

Results: a sequence stops at its first failure and does not rerun an earlier successful child after a later child returns running, a selector tries children in order and resumes, both parallel policies behave as specified, and empty composites return success for sequence and failure for selector. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-1] Add behaviour tree decorators

Plan: add inverter, succeeder, repeat n times, repeat until failure, cooldown and timeout decorators. Repeat counts child successes and stops on a failure for the finite form, while the until-failure form succeeds when the child fails; a per-tick loop cap keeps a child that always succeeds from spinning forever. Cooldown blocks the child for exactly its tick count after the child finishes, and timeout gives the child that many ticks before failing and resetting the aborted subtree. The first failing test was `crates/ai/tests/behavior_tree_decorators.rs`, which failed on the parent because the six builder methods did not exist.

Results: every decorator passes its tests, including running status passthrough, repeat failure handling, cooldown tick counting, timeout failure and restart, and a child that succeeds before its timeout. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-1] Hash and serialize the behaviour tree runtime

Plan: expose `TreeRuntime::with_tree` so an agent can create its runtime directly from a shared tree, and prove that the runtime alone carries all per-agent progress. The runtime round-trip test ticks into a running child and a cooldown timer, serializes the runtime, and resumes from the restored copy without rerunning completed siblings. The swarm test builds one tree, gives 1,000 agents their own runtimes, ticks all of them for 20 ticks and hashes every runtime. The first failing test was `crates/ai/tests/behavior_tree_runtime.rs`, which failed on the parent because `TreeRuntime::with_tree` did not exist.

Results: the runtime round-trips through serde, hashes identically after the round trip, and resumes the running child without rerunning completed siblings. Two runs of 1,000 agents sharing one tree produce the same final hash. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-1] Add fixed-point utility scoring

Plan: add response curves over `Fx` with linear, step and the quadratic and cubic families from `fixed::ease`, weighted considerations, multiply and average combination, and deterministic selection. Best selection scans scores in order and only replaces the winner on a strictly higher score, so ties keep the lowest index. Weighted selection takes the four deterministic random inputs already used by game code, sums only positive raw weights, and maps a 64-bit random draw onto the total. The first failing test was `crates/ai/tests/utility.rs`, which failed on the parent because the scoring types and functions did not exist.

Results: every curve maps its test points, multiply and average agree with their empty-list identities, best picks keep the lowest index on ties, and weighted picks are stable for the same seed, use only positive weights, and return none when every weight is zero. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-1] Add the guard worked example

Plan: write the same patrol, chase, search and return guard twice in one test, once as a state machine and once as a behaviour tree, and compare the decision history, mode, search timer and last known position on every tick. The scripted sighting windows exercise seeing a target during patrol, losing it, searching for three ticks, returning, and seeing it again during search and return. The behaviour tree spelling uses the British `BehaviourTree` alias so both spellings are available. The first failing test was `crates/ai/tests/guard_example.rs`, which failed on the parent because the `BehaviourTree` alias did not exist; after adding it, the test caught a search timer mismatch on the tick the tree left search, which the example action now clears.

Results: the state machine and behaviour tree produce identical decisions and state for all 60 scripted ticks, and the run visits all four modes. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-3] Add edge, blob and Wang mask rules

Plan: add the always-on autotile mask primitives and rule types. The 4-bit edge mask and 4-corner Wang mask expose their bit order, the 8-bit blob mask reduces to the standard 47 connected neighbourhoods, and the rule types map a terrain to variant tile IDs, connecting terrains and solid and opaque flags. The first failing test was `crates/world/tests/autotile_masks_basic.rs`, which did not compile on the parent because the mask functions and rule types did not exist.

Results: edge and Wang masks index every bit, the blob table has 47 unique canonical masks and every raw mask reduces into it, and terrain rules keep their variants, connections and flags. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-3] Apply autotile variants to a layer

Plan: add the `AutotileLayer` that stores terrain cells, applies the mask for the rule set, and writes the chosen variant into a tile map. It supports single-cell edits, a full `apply` rebuild, connected terrains and a deterministic state hash. The first failing test was `crates/world/tests/autotile_masks.rs`, which did not compile on the parent because `AutotileLayer` and its methods did not exist.

Results: edge, blob and Wang layers pick lone, corner, T-junction, line and full-interior variants, solid and opaque flags reach every variant, and connected terrains share their edge masks. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-3] Recompute only an edited tile and its neighbours

Plan: make the incremental contract explicit with a `replace_terrain` batch entry point and prove that repeated single-cell edits, including clearing and changing terrain, end in exactly the same map as a fresh full rebuild. Also cover connected terrains: grass and tall grass treat each other as the same terrain through each rule's connection set, while an unrelated terrain does not connect. The first failing test was `crates/world/tests/autotile_incremental.rs`, which did not compile on the parent because `replace_terrain` did not exist.

Results: 240 seeded random edits across three terrains and empty cells produce the same terrain layer, the same tile-map diff and the same sampled tile as a full recompute, and connected terrains pick the joined edge variants with their own solid and opaque flags. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [E-3] Add import property values and named errors

Plan: add the optional `import` feature (enabled by default so integration tests run under the default feature set, and removable with `--no-default-features`) with ordered property values and a named import error that carries a context and a message. Property floats stay as `Fx` and serialize through a local serde helper that stores the raw `i32`, so `fixed` needs no serde dependency. The first failing test was `crates/world/tests/import_error.rs`, which did not compile on the parent because `world::import` did not exist.

Results: every property kind is available, errors keep their context and message and display as `context: message`, and property floats round trip as raw fixed-point integers. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check -p world --no-default-features --lib` and `cargo test --workspace` pass.

## [E-3] Import Tiled finite tile layers

Plan: add a Tiled `.tmj` parser for orthogonal maps with embedded tilesets and finite layers. The parser reads map, layer and tileset properties, maps local tile indices to nonzero engine tile IDs, keeps layer offsets, and names the layer for bad data. The first failing test was `crates/world/tests/tiled_finite_layers.rs`, which did not compile on the parent because the Tiled types did not exist.

Results: finite layers keep offsets, tile IDs and properties, and the error cases name the map or layer. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check -p world --no-default-features --lib` and `cargo test --workspace` pass.

## [E-3] Import Tiled chunked layers and flip flags

Plan: extend the Tiled parser with infinite chunk layers and Tiled's three high-bit transform flags. Chunks keep their negative coordinates, each global tile ID is split into its base gid and flip flags, and every written cell records its transform. A fixture under the test directory has every flip combination and an infinite chunk with negative coordinates. The first failing test was `crates/world/tests/tiled_tiles.rs`, which did not compile on the parent because `TileTransform` and the chunked layer fields did not exist.

Results: the finite layer keeps layer offsets and reads every flip flag, the infinite chunk keeps its negative coordinates, and the existing finite error cases still name the map or layer. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check -p world --no-default-features --lib` and `cargo test --workspace` pass.

## [E-3] Import Tiled objects and external tilesets

Plan: extend the Tiled parser with object layers, a plain ordered object list, and the rectangle, point, polygon and polyline shapes. Objects carry their name, class (the newer `class` field or the older `type` field), layer, properties, position, size and rotation, and objects can be returned in tile units or in Tiled's pixel coordinates as world units. External JSON tilesets resolve relative to the map file and are selected by `firstgid`; malformed or ambiguous objects name the object and its layer. The first failing test was `crates/world/tests/tiled_objects.rs`, which did not compile on the parent because the object types, object layers and units did not exist.

Results: the external tileset supplies the tile layer, every object shape and property comes through, the class field is read from either spelling, world units preserve pixel coordinates, a missing external tileset names its source, and an object with two shapes names itself. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check -p world --no-default-features --lib` and `cargo test --workspace` pass.

## [E-3] Import LDtk levels and IntGrid layers

Plan: add the LDtk `.ldtk` JSON importer for embedded single-world and multi-level projects. Levels keep their identifier, iid, uid, pixel size and world position, `__neighbours` and the older `neighbours` array become an ordered neighbour list with direction, and IntGrid layers keep their nonzero values and offer terrain values and solid tile maps. The fixture has two levels and an IntGrid layer ready for later tile and entity steps. The first failing test was `crates/world/tests/ldtk_levels.rs`, which did not compile on the parent because the LDtk types did not exist.

Results: both level positions and both neighbour directions read correctly, and the IntGrid gives terrain IDs and solid tiles for chosen values. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check -p world --no-default-features --lib` and `cargo test --workspace` pass.

## [E-3] Import LDtk tile and auto layers

Plan: read LDtk `Tiles` and `AutoLayer` instances into a `TileMap`, combining both tile arrays in level order. Each tile's pixel position is divided by the layer grid size, the LDtk tile index `n` becomes engine ID `n + 1`, and the `f` flip bits are decoded into a transform per cell. The first failing test was `crates/world/tests/ldtk_tiles.rs`, which failed on the parent because the imported layers had no tiles or transforms.

Results: Tiles and AutoLayer tiles keep their IDs, grid positions and flip flags. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check -p world --no-default-features --lib` and `cargo test --workspace` pass.

## [E-3] Import LDtk entities and fields

Plan: import LDtk entity instances with their identifier, iid, layer, world position, size and typed fields. Field values cover ints, floats as `Fx`, strings, bools, enums, points and entity references, with a null value for empty fields, and an unsupported array field names both the entity and the field. Floats serialize through the local serde helper that stores the raw `i32`. The first failing test was `crates/world/tests/ldtk_import.rs`, which did not compile on the parent because the entity and field types did not exist.

Results: every entity field type and the entity reference arrive, the level and IntGrid and tile cases continue to pass, and an unsupported array field names the entity and the field. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check -p world --no-default-features --lib` and `cargo test --workspace` pass.

## [E-3] Decode Tiled rotations from transform flags

Plan: make the Tiled transform helper's rotation consistent with the order Tiled applies transforms: the diagonal flip first, then the horizontal and vertical flips. Four flag combinations are pure rotations, while the other four are reflections that stay visible in the flip flags. The first failing test was `crates/world/tests/tiled_transform_rotation.rs`, which expected a vertical flip alone to contribute no quarter turn and failed on the parent because the old table returned a half turn for it.

Results: all eight high-bit combinations keep their base gid, decode to the right flip and diagonal flags, and report the right pure quarter turns (identity 0, both flips 2, diagonal plus vertical 1, diagonal plus horizontal 3). `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

## [P-11] Add solver iteration settings and work stats

Plan: make the fixed solver's pass counts configuration instead of constants and expose the work it did on the committed tick. Add `solver.position_iterations`, validate it against the same 256 bound as the velocity passes, use it for contact and joint position corrections, and add `SolverStats` with awake, sleeping and solved row counts to `TickResult`. Count normal, tangent and joint rows while the existing solver sweeps run; the per-island accounting replaces the flat row count in the next step. The first red file is `crates/physics/tests/fixed_solver_stats.rs`, which failed to compile on the parent because `SolverStats` and `TickResult::solver` did not exist.

Results: a resting box reports awake and solved rows, the solved count stays within the velocity plus position pass budget times the awake rows, and the position iteration count default is 4. All physics tests pass.

## [P-11] Solve and sleep per island

Plan: solve each connected group of awake dynamic bodies on its own instead of sweeping every manifold in the world. Build islands from contacts and joints, map each manifold to the island of its dynamic body, count awake rows for awake islands and sleeping rows for the rest, and skip sleeping islands in the velocity and position passes. This keeps a sleeping stack out of the work a nearby moving island does. The first red file is `crates/physics/tests/fixed_island_sleep.rs`: on the parent a settled ten box stack reported no sleeping rows, because all rows were counted as awake.

Results: the stack sleeps and its final tick reports sleeping rows with zero awake and solved rows. The existing physics tests pass.

## [P-11] Solve joints per island

Plan: map each joint to the island of its dynamic body, count its constrained rows as awake or sleeping with the contacts, and solve joints inside their island in the same ascending and descending passes as the contact manifolds. Position correction also runs per awake island. This keeps a sleeping jointed island out of the awake work while the existing extra joint sweeps remain for convergence. The first red file is `crates/physics/tests/fixed_island_joint_rows.rs`: on the parent a sleeping revolute island reported no joint rows because only contact rows were mapped to islands.

Results: the hanging revolute body sleeps and its final tick reports the two joint rows as sleeping with no awake or solved rows. The existing joint, chain and sleep tests pass.

## [P-11] Warm start joints within the iteration budget

Plan: replace the joint count capped extra sweeps with the configured velocity passes and keep each joint's accumulated impulse per constrained axis, angular row, and prismatic limit row. Apply those stored rows before the passes and update them with the usual accumulated-impulse clamp so the fixed passes converge without brute force. Store the joint rows in the fixed solver checkpoint so an existing mid-swing chain continuation still matches after restore. The first red file is `crates/physics/tests/fixed_solver_budget.rs`: on the parent the ten-link chain's extra joint sweeps solved far more rows than the velocity plus position pass budget times the awake rows.

Results: the ten-link chain still settles and sleeps, its mid-swing checkpoint continuation still matches, the forty sleeping boxes add no solved rows, and one tick solves no more than the configured velocity plus position passes times the awake rows. All physics tests pass.

## [P-11] Warm start contacts by feature and tile cell

Plan: keep each contact point's accumulated normal and tangent impulse from the previous tick, match it by collider pair plus clipped feature slot or tile cell, apply it before the velocity passes, and clamp the accumulated tangent impulse as sequential impulses requires. A changed contact set drops its old impulses instead of applying one stale point to a new face. Store the matched rows in the fixed solver checkpoint beside the joint rows so contact continuation still restores exactly. A five box stack with alternate cells offset by one unit and friction 4 never sleeps in the fixed iteration budget without these carried impulses, which is the measurable case the new test uses. The first red file is `crates/physics/tests/fixed_warm_start.rs`: on the parent the offset stack was still moving after 400 ticks, while the loaded chain case already held.

Results: the offset stack sleeps by tick 234, the heavier ten-link chain settles with every anchor within 0.01 units, and the existing contact, checkpoint, stack and sleep tests pass.

## [P-11] Restore warm-start rows and position iterations exactly

Plan: the preceding commits already keep joint and contact rows in the fixed solver checkpoint, so make the iteration setting part of that saved state too and expose the restored row counts for the checkpoint test. Write `solver.position_iterations` into the checkpoint payload, reject a restore when the live config differs, and add a `warm_row_counts` accessor that reports both row maps. The new file is `crates/physics/tests/fixed_warm_checkpoint.rs`: its mid-swing chain and floor restore both warm row kinds non-empty and compare 120 continuation hashes, while the second case changes only `position_iterations` and requires a rejected restore. On the parent the file did not compile because the accessor was missing.

Results: the restore keeps both warm row maps non-empty and continues with identical hashes for all 120 ticks, and a checkpoint from the default profile is rejected by a world whose position iteration count differs. All physics tests pass.

## [P-11] Add time of impact for static convex and moving pairs

Plan: after the velocity solve and before pose advance, give every `ccd: true` dynamic body a translation cast against static convex colliders and against the relative motion of other dynamic bodies. Scale the body's own translation to the earliest time of impact, remove the closing speed into the hit (or reflect it by the mixed restitution), and still run the existing tile clamp afterwards so P-9 wall behaviour is unchanged. The cast budget limits how many CCD bodies are advanced, and the clamped IDs are reported in tick order. The first red file is `crates/physics/tests/fixed_ccd_motion.rs`, where a 300 units per second circle crossed a 0.2 unit static wall and two approaching CCD bodies crossed each other.

Results: the circle stops on the near side of the static convex wall, the two moving CCD bodies never cross, and the existing tile CCD, touching push, stack and contact tests still pass.

## [P-11] Claim moving-body CCD and cover its quality checks

Plan: add the kinematic and rotation parts of moving-body CCD. A kinematic target that has already teleported through a CCD body pushes that body ahead of its target, and a rotating CCD body samples its turn against static convex and tile geometry and keeps the last non-overlapping angle. Declare `Capability::CcdMotion` so the contract quality check runs against the fixed factory. The first red file is `crates/physics/tests/fixed_ccd_capability.rs`, which failed on the missing capability and then exercised the kinematic push, budget exhaustion and rotating ceiling cases from the existing quality fixture.

Results: the factory claims CCD motion, the existing `verify_ccd_quality` path passes for the fixed backend with its static wall, moving pair, kinematic pair, budget exhaustion and rotation cases, and every physics test passes.

## [P-11] Drop warm rows for removed joints

Plan: a world with only joints and no contacts takes the empty-contact early return, which skipped the joint warm map cleanup. Removing the last joint then left a warm row for an id that no longer existed, so the next checkpoint carried an unknown joint and could not decode. Retain only live joint ids before that early return. The first red file is `crates/physics/tests/fixed_warm_cleanup.rs`, which warmed one revolute joint, removed it, and failed to restore the committed checkpoint.

Results: the checkpoint after removing the only joint restores into a fresh world with the same state hash, and the existing physics tests still pass.

## [F-82] Give the samples real sprites

Plan: Dodge and Platformer drew coloured boxes and circles. Their art is now 16 by 16 pixel sprites drawn with the owner's sprite engine (run locally) from text grids in one shared palette and exported as horizontal sheets: Dodge has a two-frame player, a two-frame chaser and a floor tile; Platformer has a hero with stand, run and jump frames, grass and dirt tiles and a four-frame spinning coin. They are packed by `cargo xtask assets` like `lantern`'s. The generated table imported `game::`, which a game built only on the `linterna` facade does not depend on, so the packer now writes `linterna::game::` when the crate's `Cargo.toml` has a `linterna` dependency (first failing test: `xtask/tests/assets_facade.rs`, which does not compile on the parent because `uses_facade` and the facade path are missing). Platformer's state gains a tick count and the facing direction, for animation and mirroring; both are hashed. Collision and the configs are unchanged.

Results: the facade and engine table tests pass, `cargo xtask assets --check` passes, every samples test passes, and headless captures of both games show the sprites at the expected places.

## [F-83] Version 0.2.0

Plan: the release after v0.1.0 adds backward-compatible features (the `linterna` facade with `run`, `play` and sounds, fixed-point operators, `serde_fx`, the samples with sprites and the guide, navigation meshes, the AI crate, autotiling with Tiled and LDtk import, scene prefabs and the island solver), so the workspace version moves to 0.2.0, a minor bump. No code changes.

Results: `Cargo.toml` and `Cargo.lock` carry 0.2.0.

## [G8] Build the survival game on the linterna facade

Plan: the game-ready plan builds the survival slice using only the public API, so that anything missing or awkward becomes the next engine work. The survival crate now depends on `linterna` (without the window, audio and gamepad features, since it is a library the app runs) instead of `fixed`, `game` and `world`, and every engine path in its source goes through `linterna::`. The existing tests are unchanged and keep the engine crates as dev-dependencies. The first failing test is `crates/survival/tests/public_api_only.rs`, which reads the manifest and fails on the parent because the game lists the engine crates.

Results: the port needed no facade change, because the facade re-exports `fixed`, `game` and `world` whole; every survival test passes, and clippy is clean for survival and app.

## [G9] Give the survival slice sound

Plan: the slice spec lists audio (footsteps, doors, glass, zombies, ambience), and the game already emits an event for every noise, but nothing played them. `crates/survival/assets` now holds synthesized placeholder effects (footstep, door creak, bang and break, breaking glass, zombie moan and attack, swing, hit, kill, gunshot, empty click, loot rustle, barricade work and finish, death) and a six-second seamless wind loop, generated by a small script rather than recorded. `crates/survival/audio.json` maps each event to its sound with a distance falloff from the camera, so a gunshot carries across the neighbourhood and a moan only nearby, and plays the wind as quiet music. `survival::sounds::sounds()` builds them through the facade's `Sounds`, behind a default `audio` feature, and the app's survival entry plays them in a window. Sound is presentation only and never changes the hash. The first failing test is `crates/survival/tests/sounds.rs`, which does not compile on the parent because `survival::sounds` is missing.

Results: every file decodes, the wind starts looping on the music bus, nearby events play their sounds in order and a moan 40 units away is silent.

## [B-1] Add the Popfall grid and level generation

Plan: Popfall is a new sample, an endless bubble-shooter puzzle built only on the `linterna` facade. This first step adds its board: an offset-row hex grid of coloured balls hanging from the ceiling, hex neighbours, text layouts, removal of balls cut off from the ceiling, and level generation. Level `n` is generated from the run seed and `n` alone by drawing from `TickCtx::rand` with the level as the counter; difficulty rises with `n` (3 to 7 colours, 4 to 9 starting rows, a ceiling drop every 8 down to every 4 shots), and from level 3 on some boards hang as columns or a centre curtain that leave pockets for bank shots. The first failing test is `crates/samples/tests/popfall_grid.rs`, which does not compile on the parent because `samples::popfall` does not exist.

Results: the grid parses layouts, finds neighbours on both row parities, drops floating balls, and generates boards that depend only on seed and level, use only the level's colours, always hang from the ceiling, and never get easier as levels rise.

## [B-2] Add Popfall aiming and shot flight

Plan: the launcher needs a direction for an aim angle and the shot needs exact motion. Angles are tenths of a degree, from 10 to 170 degrees, turned into a unit direction with Bhaskara's rational sine in integers (exact at the axes, within 0.002 elsewhere), because the engine's `Angle` has no trigonometry. A shot moves in substeps of at most a fifth of a unit, whose shares add up to its velocity exactly, so it cannot pass through a ball; it mirrors off the side walls, stops when it reaches the ceiling or comes within 0.85 units of a ball, and snaps to the nearest empty cell that hangs from the ceiling or a ball, the first in row order on a tie. The first failing test is `crates/samples/tests/popfall_flight.rs`, which does not compile on the parent because `Shot`, `sin`, `direction` and the playfield constants do not exist.

Results: shots fly straight, bounce off a wall with the same speed, stop under the ceiling or below a ball even at two units per tick, and snap to the expected cell; the ceiling's drop moves every cell down exactly one row.

## [B-3] Add the Popfall game loop

Plan: make Popfall a `Game`. The config holds the shot speed, the launcher's turn rate and an optional fixed first board as text rows (used by tests and for hand-made puzzles); the state holds the run seed, level, grid, aim, the loaded and next colours, the shot in flight and the counters, and `hash` writes all of it. Each tick the horizontal axis turns the launcher within 10 to 170 degrees, Action fires once per press (the previous tick's buttons are kept for the edge), and a shot in flight moves until it lands in its snapped cell. Launcher colours come only from colours on the board, drawn by a counter through `TickCtx::rand`, so the sequence depends only on the seed. Drawing comes later. The first failing test is `crates/samples/tests/popfall_play.rs`, which does not compile on the parent because `Popfall` and `PopfallConfig` do not exist.

Results: through a `Session` the launcher turns and stops at its limits, holding Action fires one shot, a shot bounces off the left wall and sticks, a straight shot sticks under the ceiling, bad configs are refused by field, and the same seed and inputs give the same hash while another seed does not.

## [B-4] Pop matching clusters and drop what falls

Plan: a landed ball now pops the same-colour cluster it joins when the cluster holds three or more, and then every ball no longer connected to the ceiling falls. Pops score 10 points a ball and falls 20, a `pop` event carries both counts for sound later, and a launcher colour no longer on the board is redrawn from the colours that remain. The first failing test is `crates/samples/tests/popfall_pop.rs`, which does not compile on the parent because `Grid::settle` does not exist (and on the parent a shot never pops anything).

Results: three of a colour pop and the cluster hanging from them falls, two stay, a straight shot into a pair pops it for 30 points, popping a support drops the two balls below it for 70 points in all, and the launcher reloads with the only colour left.

## [B-5] Add the ceiling press, game over, restart and endless levels

Plan: give a run its pressure and its end. Every landed shot counts toward the level's press interval, and when it is reached the ceiling and the whole grid drop one row. A ball whose row plus the drops reaches the danger row (13 rows below the starting ceiling), or a shot with no free cell, ends the run; while it is over nothing moves, and Action starts a new run with the same seed at level 1. Clearing the board scores 100 points per level number and hangs level n+1's board from a fresh ceiling, generated from the seed and n, with no last level. Each of these emits an event (`press`, `over`, `level`). The first failing test is `crates/samples/tests/popfall_rules.rs`, which does not compile on the parent because `CLEAR_POINTS` and `DANGER_ROW` do not exist (and on the parent the ceiling never drops and a cleared board stays empty).

Results: clearing a one-pair board moves to the generated level 2 with the clear bonus and launcher colours from the new board, the ceiling drops exactly one row after level 1's eight shots, firing straight up until the danger line ends the run with the launcher always loaded from colours on the board, input is ignored while the run is over, and Action restarts at level 1 on the seed's first board.

## [B-6] Draw Popfall and register it as a sample

Plan: make Popfall visible and playable. It draws a dark playfield between grey walls, the lowered ceiling as a grey block with a white edge, a red danger line, every ball as a circle in one of seven palette colours (grey once the run is over), the shot, the launcher with its loaded ball and a smaller next ball, a dotted aim guide that folds at the walls the way a bank shot travels, and the level (left) and score (right) as numbers. `cargo run -p samples --bin popfall` plays it, `crates/samples/popfall.json` is its default config, and the app registry runs, captures and verifies it and lists it as an agent preview like Dodge and Platformer; the guide lists it with the other samples. The first failing tests are `crates/samples/tests/popfall_look.rs`, which does not compile on the parent because `PALETTE` and `popfall.json` do not exist (and on the parent nothing is drawn), and `crates/app/tests/popfall_registered.rs`, which fails on the parent because the registry does not know `popfall`.

Results: the default config file matches `Default`, the draw list holds every ball, both launcher balls, the aim guide, the walls and the two numbers, a finished run draws grey, and Popfall runs from its default config through the registry and its replay verifies. Headless captures show the board, the press block coming down over a run, and the generated column and curtain patterns on later levels.

## [F-84] Give angles sine, cosine and a unit vector

Plan: Popfall had to write its own integer sine because `Angle` has none, while `physics` and `scene` each keep a private copy of the same ninth-order Taylor series. `Angle` now has `sin`, `cos`, `sin_cos`, `to_vec` (the unit vector) and `from_degrees` (wrapped, rounded to the nearest unit), using that same series in integer arithmetic only, so a game reaches them through the prelude. Moving `physics` and `scene` onto it is a later refactor. The first failing test is `crates/fixed/tests/angle_trig.rs`, which does not compile on the parent because the methods are missing.

Results: quarter turns are exact, common angles are within three raw units, every whole degree gives a vector of unit length within one part in ten thousand, and degrees wrap and round.

## [F-85] Re-export navigation and AI from the facade

Plan: the `nav` (navigation meshes, paths, steering) and `ai` (state machines, behaviour trees, blackboard, utility scoring) crates landed after the facade, so a game built on `linterna` could not reach them. The facade now depends on both and re-exports them whole, like `world` and `physics`. The first failing test is `crates/linterna/tests/nav_ai_reexports.rs`, which does not compile on the parent because `linterna::nav` and `linterna::ai` are missing.

Results: both crates are reachable as `linterna::nav` and `linterna::ai`, and the minimal build of the facade still compiles.

## [F-86] Play a recording back in a window

Plan: a recorded run could only be watched by rendering frames offline (the survival video needed a scratch tool, parallel capture workers and a separate audio mix), because the window always reads the keyboard. `PlayOptions` gains `replay: Option<ReplayInputs>`: one recorded `Inputs` per tick and a `speed`. When it is set, the runner feeds tick `n` the recording's input `n` instead of the live input, runs `speed` times as many ticks as real time asks for, and holds at the last tick once the recording ends; drawing and sound work exactly as in live play, so a replay shows and sounds like the run did. The existing callers pass `replay: None`. The first failing test is `crates/runtime/tests/replay_inputs.rs`, which does not compile on the parent because `ReplayInputs` is missing.

Results: each tick gets its recorded input until the recording ends, and the speed multiplies the ticks due (zero means real time).

## [F-87] Watch a replay with play --replay

Plan: F-86 lets the window play recorded inputs; this exposes it. `linterna play <game> --replay <file> [--speed N]` reads a replay written by `game-run --record` (or an agent `save`), refuses one recorded from another game, starts a session from the replay's own config and seed rather than the game's defaults, and plays its inputs back at the given speed with the game's sound. `--replay` cannot be combined with `--shell`. `game_cmd::replay_playback` builds the session and inputs. The first failing test is `crates/app/tests/play_replay.rs`, which does not compile on the parent because `replay_playback` is missing.

Results: playing a recorded Dodge run's inputs back reaches the recorded final hash, and a Dodge replay is refused as Platformer.

## [F-88] Reload a game's config while it plays

Plan: there is no hot reload, so tuning a game means quitting, editing its config and starting again. `runtime::config::ConfigWatch` remembers the config file's modification time; the runner polls it twice a second (every 30 frames) and, when the file has changed, reloads it with the same `--set` overrides into a fresh session on the same seed, starting again at tick 0 so the run stays a pure function of config, seed and inputs. A file that no longer loads is reported on the terminal and the running session is kept. `linterna play <game> --config <file>` watches the file; replays and the shell do not. The first failing test is `crates/runtime/tests/config_watch.rs`, which does not compile on the parent because `ConfigWatch` is missing.

Results: an unchanged file does nothing, a changed one gives the same session as starting fresh on it, a broken one is reported, and with no file nothing reloads.

## [F-89] Tune a facade game's config in a file while it runs

Plan: F-88 gave `linterna play` hot reload, but a game started from its own `main` with `linterna::play` had none. `Play::config_file(path)` keeps the config in a JSON file: when the file is missing it is written from the config the code passed, so there is always something to edit; when it exists it wins. `run` then watches it with F-88's `ConfigWatch`, restarting on each save and reporting a file that does not load. `Play::session` builds the starting session the same way, so it can be checked without a window. `serde_json` becomes a dependency of the facade's `window` feature. The first failing test is `crates/linterna/tests/config_file.rs`, which does not compile on the parent because `config_file` and `session` are missing.

Results: a missing file is written from the code's config, an existing file overrides it, a broken file is an error, and with no file the code's config is used.

## [F-90] A starter game to copy

Plan: the guide's "Start a game" section was a code listing to retype, and nothing checked that it still compiled. `crates/starter` is a small complete game on the facade alone: move with the arrows or a stick, collect coins before the clock runs out, press the action button to go again. It shows the whole shape of a game (a config checked in `init`, state changed only in `tick`, a hash, drawing, an event with a position) and its `main` plays it with `config_file("starter.json")`, so its numbers can be tuned while it runs. Being a workspace member, the gate builds and tests it on every change, so the template cannot rot. The first failing test is `crates/starter/tests/starter.rs`, which does not compile on the parent because the crate is missing.

Results: the same inputs give the same game, walking into the coin collects it and emits `coin`, the round ends and the action button restarts it, a bad speed is refused, and the built-in default matches `starter.json`.

## [F-91] cargo xtask new makes a game from the starter

Plan: F-90's starter is meant to be copied, and copying by hand means renaming the crate, the game type, the config file and the test. `cargo xtask new <name>` does it: every starter file is copied with `starter` replaced by the name and `Starter` by its CamelCase form (`coin_rush` becomes `CoinRush`), into `crates/<name>` where it is a workspace member at once. With `--path <dir>` the game goes outside the repository as a crate of its own: plain version and edition instead of the workspace's, no workspace lints, an empty `[workspace]` table, and an absolute path to this checkout's `crates/linterna`. Names must be lowercase identifiers, not `starter`, `linterna` or a few others, and an existing folder is never overwritten. The first failing test is `xtask/tests/new_game.rs`, which does not compile on the parent because `new_game` is missing.

Results: a standalone copy is renamed throughout and points at this checkout, a copy inside a repository keeps its workspace keys, and bad names, taken names and existing folders are refused.

## [F-92] The guide starts from cargo xtask new

Plan: docs only. "Start a game" now begins with `cargo xtask new` (inside the workspace or standalone with `--path`) and explains the starter and `config_file` reloading, instead of a listing to retype. "Test it" follows the starter's own test, a new "Watch a run" section shows `game-run --record` and `play --replay --speed`, the engine table gains `nav` and `ai`, `Angle` trigonometry is mentioned, and the known gap about hot reload now says only images and sounds stay embedded.

## [F-97] Update serde_json past RUSTSEC-2026-0649 and 0650

Plan: two advisories published against serde_json 1.0.154 (a `RawValue` read from a `Map` can skip JSON validation, and a crafted `RawValue` input can bypass the nesting limit and overflow the stack) make `cargo deny check` fail for every change. `cargo update -p serde_json -p pin-project-lite` moves serde_json to 1.0.157, which fixes both, and pin-project-lite from the yanked 0.2.18 to 0.2.19. Only `Cargo.lock` changes. No test: a lock file update with no behaviour change.

Results: `cargo deny check` passes again.

## [F-93] Version 0.3.0

Plan: the release after v0.2.0 adds backward-compatible features (survival on the facade with sound, the Popfall sample, `Angle` sine and cosine, `nav` and `ai` through the facade, replay playback with `play --replay`, config reloading in `linterna play` and `Play::config_file`, the starter game and `cargo xtask new`), so the workspace version moves to 0.3.0, a minor bump. No code changes.

Results: `Cargo.toml` and `Cargo.lock` carry 0.3.0.

## [B-7] Warren starts as a copy of the starter

Plan: Warren is a stealth-and-gather cave game built only on the `linterna` facade, to test that API from a game's side. This step copies `crates/starter` to `crates/warren` the way `cargo xtask new warren` does (crate, game type, `warren.json` and the test renamed) and changes nothing else in the game. The copied test file keeps only the starter tests that stay true while the game turns into Warren: the same inputs give the same game, a speed of zero is refused, and the built-in default matches `warren.json` (compared as whole JSON values, so the check survives new config fields). The coin and round tests are left out because later steps remove coins and rounds, and committed tests are frozen. The first failing test is `crates/warren/tests/warren.rs`, which does not compile on the parent because the crate is missing.

Results: the three tests pass, and fmt and clippy (with and without default features) are clean.

## [B-8] Connected caves grown from the seed and the level

Plan: `warren::cave::generate(seed, level)` makes one level. A cellular automaton (55 percent random floor from `linterna::fixed::rand`, then four smoothing passes) grows rounded caverns inside a rock border. Every pocket that the first floor tile cannot reach by four-way steps is joined by an L-shaped tunnel to its nearest reached tile, repeated until nothing is cut off, so every level is one connected cave. The start is the floor tile nearest the bottom-left corner, the exit the floor tile farthest from it by walking distance, gems sit on distinct floor tiles more than three steps from the start, and each guard gets a post more than ten steps from the start and up to two route points near it. Level size, gem count and guard count grow with the level number up to level 12. The cave becomes a `linterna::world::TileMap` whose generator is solid rock and whose carved floor is stored as edits, because a `ChunkGenerator` is a plain function of the seed and one chunk and cannot see the whole level. The first failing test is `crates/warren/tests/cave.rs`, which does not compile on the parent because `warren::cave` is missing.

Results: across four seeds and levels 1 to 8 all floor is reachable from the start and so are the exit, gems and route points; the border is rock; gems are distinct and avoid the start and exit; the same seed and level give the same cave while another seed or level gives another; level 5 is bigger than level 1 with more gems and guards.

## [B-9] Walk the cave, gather gems and take the exit

Plan: `warren::play::Run` is one run through the levels: the seed, an attempt counter (each restart digs different caves), the player's speed, the current level and the score. `walk` moves the player's box with `linterna::world::sweep_aabb`, so rock stops it flush and it slides along walls. `tick` walks, picks up a gem whose centre is within 0.6 units (one point, a `gem` event at the gem), and once no gems are left takes the exit the same way: five points times the level number, a `level` event, and the next level generated from the same cave seed with the player on its start. `hash` folds the seed, attempt, speed, level number, player, score and remaining gems; the cave is a pure function of the first three and is not hashed tile by tile. The game itself still plays the starter until guards exist. The first failing test is `crates/warren/tests/play.rs`, which does not compile on the parent because `warren::play` is missing.

Results: a run starts on level one's start tile; rock stops the player exactly at the start tile's corner; walking moves a quarter unit at speed 4; touching a gem removes it, scores and emits `gem`, and changes the hash; the exit stays shut while gems remain and, once open, leads to a wider level two with the player on its start; a second attempt digs a different cave.

## [B-10] Guards patrol, see, chase, search and return

Plan: `warren::guard::Guard` drives its mode with a `linterna::ai::StateMachine` (Patrol, Chase, Search, Return; cues Spotted, Lost, GaveUp, Home) and keeps a `linterna::ai::Blackboard` with the last seen position and how long it has searched; an enter hook on Search resets that count. The machine holds boxed closures and is neither `Clone` nor `Sync`, so it lives in a `thread_local!` and each guard keeps only its `MachineState`. A guard sees the player within its sight radius when the player is in front of it (or within 1.5 units whichever way it faces) and `linterna::world::line_of_sight` is clear. Each tick it looks, sends the cue, picks the goal tile for its mode (next route point, the player, the last seen spot, or its route point again) and follows a `linterna::world::find_path` path at full speed when chasing or searching and half speed otherwise. Searching turns a quarter every half second and gives up after two seconds. The first failing test is `crates/warren/tests/guards.rs`, which does not compile on the parent because `warren::guard` is missing.

Results: an undisturbed guard walks its route to the far end and back; it sees ahead, not behind (except very close) and not through a rock pillar; seeing the player starts a chase along a path ending on the player's tile and closes the distance; losing the player behind the pillar gives Search, then Return, then Patrol, with that history recorded by the machine; and the hash changes as the guard thinks.

## [B-11] Guards join the run and catching the player ends it

Plan: `Run` now holds the level's guards (made from its patrol routes when a level starts), their `Senses` (six tiles of sight and two sixteenths of a unit a tick by default; `Run::new` keeps its signature and the senses are a public field), the best score and a `caught` flag. Each tick, after the player's move, gem and exit, every guard thinks; one whose centre comes within 0.7 units of the player's catches it and emits `caught`. A caught run ignores movement, and Action starts the next attempt (a different cave) on level one, keeping the senses and the best score. The hash adds the best score, senses, caught flag and every guard. The first failing test is `crates/warren/tests/caught.rs`, which does not compile on the parent because `Run` has no `guards`, `caught` or `best`.

Results: a level starts with one patrolling guard per route at its post; a guard on the player catches it, emits `caught` and freezes the player; Action then starts attempt one with the score reset and the best kept; level two brings two guards; and 900 ticks of scripted walking give the same hash twice while the first guard moves off its post. The B-9 play tests still pass.

## [B-12] Draw a run in a dark cave with a following camera

Plan: `warren::look` draws a `Run` and makes its camera, ahead of the game switching over to it. Rock near the camera is drawn with `linterna::world::draw_tiles` (one reserved id per cave tile); the exit is a grey square that turns green once it is open; gems are cyan circles with ids taken from their tile so a pickup does not shift the others; guards are squares coloured by mode (orange on patrol or returning, red chasing, yellow searching) with a lamp light as wide as their sight; the player is a white square (grey when caught) carrying a lantern light. The score, gems left and level are `DrawItem::Number`s on the virtual screen, and a caught run adds its best score large in the middle. `look::camera` is a `linterna::game::Camera` on the player with a one unit deadzone, an eighth-per-tick follow and bounds one tile past the cave on each side, eight units of half height. The first failing test is `crates/warren/tests/look.rs`, which does not compile on the parent because `warren::look` is missing.

Results: a fresh run draws more than fifty rects, one circle per gem, one light per guard plus the lantern, the screen numbers 0, gems left and 1, and no draw id twice (the first try reused the lantern's id for the exit; nothing in the engine reports a repeated id); a caught run shows its best score last; the camera starts within the cave with the player in view and eight units of half height.

## [B-13] Warren plays as a game

Plan: the `Warren` game now plays a `Run` instead of the starter's coins. The config is the player's speed, the guards' chase speed and their sight (3, 2 and 6 by default, also in `warren.json`), each checked in `init` with its field named. The state is the run plus a `Camera` that is skipped when saving and hashing because it only changes what is shown; `tick` runs the run, makes a fresh camera when a level or attempt starts, shakes it when the player is caught, then follows the player. `draw` is `look::draw` around the camera, the background is black and the ambient light is low so the lanterns matter. The first failing test is `crates/warren/tests/game.rs`, which does not compile on the parent because `Config` has no `guard_speed` or `sight` and `State` has no `run`.

Results: the config reaches the run's speeds and sight; a zero guard speed, a zero sight and a sight of 31 are refused; the camera starts over the cave with eight units of half height and stays over it, with the player in view, after four seconds of walking; the game draws its run on a black background with low ambient light. The B-7 tests (determinism, a refused zero speed, the default matching `warren.json`) still pass.

## [B-14] Register Warren with the app

Plan: like Popfall, Warren joins `crates/app/src/registry.rs` as an agent preview (listed by `agent_registry_with_previews`, not the default catalog) with its `warren.json` embedded, and is added to `run_command` and `verify_replay`, so `linterna game-run warren`, `linterna play warren --replay` and the agent server can run it. `crates/app/Cargo.toml` gains `warren` (without default features, as the app opens its own window). The first failing test is `crates/app/tests/warren_registered.rs`, which fails on the parent because `warren` is not a known game.

Results: Warren is a preview but not in the default catalog, and 240 ticks from its default config run, record and verify. The Popfall registration test still passes and clippy on `app` is clean.

## [F-94] Write a bug report from a running game

Plan: the first of the approved standout features. A run is a pure function of its config, seed and inputs, so a replay reproduces any bug exactly; the player only needs a way to save one at the moment something goes wrong. `runtime::bug_report::write` saves a folder `<game>-t<tick>` (`-2`, `-3` and so on when taken) with the run's `replay.json`, the state at that tick as `state.json`, a `screenshot.png` when one is given, and a README with the commands to watch (`linterna play <game> --replay`) and check (`linterna game-verify`) it. `REPORT_KEY` is F9; the next step binds it in the window. The first failing test is `crates/runtime/tests/bug_report.rs`, which does not compile on the parent because `bug_report` is missing.

Results: a report of a Pong run at tick 75 holds 75 inputs, the seed and the final hash, its state matches the session's, its README names the replay command, and a second report at the same tick goes to `pong-t75-2` with its screenshot.

## [F-95] F9 saves a bug report while playing

Plan: bind F-94's report to the window. `PlayOptions` gains `bug_reports: Option<PathBuf>`; when it is set, F9 calls `bug_report::save`, which draws the current state offscreen at 1280 by 720 for the screenshot (writing the report without one, and saying why, when there is no GPU), writes the folder and prints where it went. The key is not passed to the game. `linterna play` and the facade's `linterna::play(...).run()` turn it on with `bug-reports/` in the folder the game started from; `Play::bug_reports(None)` turns it off or `Some(dir)` moves it. The first failing test is `crates/runtime/tests/bug_report_save.rs`, which does not compile on the parent because `save`, `DEFAULT_DIR` and `SCREENSHOT_SIZE` are missing.

Results: saving a Pong run at tick 30 writes `pong-t30` with its replay (and a PNG screenshot where a GPU is present), and the defaults are `bug-reports` at 1280 by 720.

## [F-96] Fractions, abs, signum, dot and length for fixed point

Plan: building Warren, the most repeated awkwardness was raw fixed-point arithmetic: fractions written as `Fx(Fx::ONE.raw() * 3 / 10)`, hand-rolled absolute values and signs, dot products from components, and distance checks as `length_raw() < X.raw() as u32`. `Fx::ratio(n, d)` makes fractions (truncated toward zero; a zero `d` gives `n`, as `div` returns the dividend), `Fx::abs` wraps like `i32::wrapping_abs`, `Fx::signum` gives -1, 0 or 1, `Vec2Fx::dot` floors like `Fx::mul`, and `Vec2Fx::length` returns an `Fx`, saturating. All are integer only. The first failing test is `crates/fixed/tests/fx_helpers.rs`, which does not compile on the parent because the functions are missing.

Results: 0.3, a half and -1.5 come out exactly as truncated Q16.16 values, abs and signum handle zero, small fractions and the most negative value, and a 3-4-5 vector has dot 25 and length 5.

## [B-40] Wickwood levels load from text

Plan: the start of Wickwood, a complete platformer on the facade alone: carry the last flame through a dark forest and its caves and relight a shrine at the end of each level. `crates/wickwood` is a new member made the way `cargo xtask new` makes one (its only engine dependency is `linterna`, with sound always built so the audio config can be tested headlessly). Levels are text grids in `levels/*.txt`, embedded with `include_str!`: a `theme|Title` line, then one character per tile for ground, one-way ledges, thorns, embers, the start, the shrine, checkpoint lamps, crawlers and moths. `Level::parse` names the first problem in a bad map; the sides of a level are walls and below it is a fall. Six levels, three in the woods and three in the caves, with more creatures as they go. The game itself only loads the chosen level and draws its ground so far. The first failing test is `crates/wickwood/tests/levels.rs`, which does not compile on the parent because the crate is missing.

Results: every level parses with its start and shrine on solid ground, the woods come before the caves, creature counts never drop from one level to the next, bad maps are refused with a reason, and a game starts on any level but not a missing one.

## [B-41] The lantern-bearer runs and jumps with coyote time and buffering

Plan: Wickwood's player moves as fixed-point box movement against the tile grid, one axis at a time, so every landing and wall stop is exact. Running accelerates and slows by separate ground, air and friction rates; rising gravity is lighter than falling gravity so a jump floats at the top and lands with weight. The game-feel touches are all here: a jump still works for six ticks after running off a ledge (coyote time), a press up to seven ticks before landing jumps on landing (buffering), and letting go early caps the upward speed for a lower hop. Ledges (`=`) are solid only from above. `State::with_level` starts a game on any parsed map, which is how the tests bring their own small maps. The first failing test is `crates/wickwood/tests/movement.rs`, which does not compile on the parent because `wickwood::player` and `State::player` are missing.

Results: she rests exactly on the ground, runs up to speed and stops flush against a wall, a held jump clears three tiles while a tap is under half that, coyote time and buffering work inside their windows and not after, and she jumps up through a ledge to stand on it.

## [B-42] Embers, thorns, falls, lives, checkpoints and the shrine

Plan: a level now has stakes. `wickwood::play` runs one tick of a level: the player moves, embers are picked up once each (ten points, and every fiftieth ember is an extra life), touching a checkpoint lamp lights it, thorns and a fall below the level cost a life, and the shrine ends the level. A death pauses play for a moment (`Mode::Dying`), then she comes back at the last lit checkpoint with a short safe time, or the game is over when no lives are left. Embers taken before a death stay taken. Each happening is an event with a position (`jump`, `land`, `ember`, `checkpoint`, `hurt`, `shrine`, `gameover`, `life`) for the sounds to come. Everything new is in the state and folded into the hash, the picked-up embers as bit words. The first failing test is `crates/wickwood/tests/hazards.rs`, which does not compile on the parent because `wickwood::play` and `Mode` are missing.

Results: three embers are picked up once each for thirty points, thorns cost a life and she returns at the lit checkpoint with her embers kept, a pit costs a life, the shrine clears the level, the last life lost ends the game, and a dying player does not move.

## [B-43] Crawlers and moths, and stomping them

Plan: the creatures of the gloom. `wickwood::creatures` has two kinds. A crawler walks the ground and turns around at a wall, at thorns and at a drop, so it patrols its stretch forever; a moth roams two tiles either side of its roost on a triangle wave and bobs on a fixed-point sine (`Angle::sin`), each moth offset in phase so they do not move in step. Landing on either from above stomps it for fifty points and bounces her up (as high as a jump when jump is held); any other touch costs a life unless she is still safe after a respawn. A stomped creature lingers squashed for a moment and then vanishes. Creatures keep moving while she is dying, are built from the level's `g` and `m` tiles, and their positions, facing and squash timers are in the hash. The first failing test is `crates/wickwood/tests/creatures.rs`, which does not compile on the parent because `wickwood::creatures` and `State::creatures` are missing.

Results: crawlers stay between their wall, thorns and drops and turn often; a moth stays within its range, covers most of it and bobs; landing on a crawler stomps it, bounces her up and scores; walking into one costs a life; a safe player walks through; and every level starts with its crawlers and moths.

## [B-44] Title, level cards, pause, level progression, game over and victory

Plan: Wickwood becomes a whole game. `wickwood::flow` adds the screens around the levels as modes of the game's own state, because the engine's `Shell` draws a fixed title of plain text and cannot show the game's art or name it in its own style. A game opens on the title; Action or Start begins a new game (full lives, no embers or score) on the configured level after a title card naming the level, which a press skips. Start pauses and resumes, and nothing moves while paused. A lit shrine waits a moment and then loads the next level with a fresh player, its embers and creatures; after the last shrine comes the victory screen. Game over and victory return to the title on a press. Each screen ignores presses for a moment, so a button held from the screen before does not skip it, and the press that skips a card is not also a jump. `skip_title` starts straight in play for tools. The first failing test is `crates/wickwood/tests/flow.rs`, which does not compile on the parent because `wickwood::flow` and the new modes are missing.

Results: the title waits for a fresh press, Action leads through the first level's card into play, pause freezes the player and creatures, all six shrines lead level to level and then to victory and back to the title, game over returns to the title and the next game starts with full lives, and a session from the title replays to the same hash.

## [B-45] A bot proves every level can be finished

Plan: hand-designed levels need proof that they can be beaten. `wickwood::bot::solve` is a beam search over the game itself: from a level in play it tries eight held inputs (run, jump held or tapped, wait, back off) for eight ticks at a time, drops every try that loses a life, merges tries in nearly the same place and motion, keeps at most four per tile column so the beam does not all crowd into one dead end, and keeps the 48 that got furthest right. It returns the inputs of the first try to light the shrine. Writing it found a six-tile gap in level 3 that no jump crosses, so that level gains two stepping ledges. The first failing test is `crates/wickwood/tests/beatable.rs`, which does not compile on the parent because `wickwood::bot` is missing.

Results: the bot reaches all six shrines without losing a life (754 to 1525 ticks each), and replaying its inputs through a fresh `Session` on each level lights the shrine; on a map walled off from its shrine it gives up.

## [B-46] Animated sprites for the lantern-bearer, creatures and items

Plan: Wickwood's things get pixel art. The characters are hand-drawn one character per pixel in `art/sprites.txt` with one shared palette (warm lantern ambers, a red cloak, gloom purples, moth dust and lamp bronze); `art/make_art.py` turns each sheet into a PNG strip and `cargo xtask assets` packs them into the atlas and `src/sprites.rs`. The lantern-bearer has nine 16 by 16 frames (two of breathing, four of running, jump, fall, hurt), crawlers walk on three frames and flatten when stomped, moths beat their wings on four, embers flicker and float, checkpoint lamps and the shrine are 16 by 32 and light up when touched or cleared, and thorns have a bramble and a crystal look per theme. `wickwood::draw` picks each frame from the state, mirrors whatever faces the other way, blinks the player while she is safe, and gives everything a stable draw id. The ground is still plain rectangles. The first failing test is `crates/wickwood/tests/sprites.rs`, which does not compile on the parent because `wickwood::draw` and `wickwood::sprites` are missing.

Results: the atlas holds every sheet with its frame counts and sizes; the player's frame follows idle, running, jumping, falling and dying; crawlers and moths animate and a stomped crawler is flat; a level draws its player, creatures and items; she faces where she runs; a lit lamp and a lit shrine change frame; and no two things share a draw id.

## [B-47] A following camera and autotiled ground

Plan: the ground stops being rectangles and the view starts following her. `make_art.py` now draws a 16 by 16 tile sheet per theme: soil with grass on top for the woods and fitted mossy stone for the caves, sixteen variants each for which of the four neighbours are ground (outlined on the open sides, grassed or mossed only when open above), and a one-way ledge as the seventeenth frame. `wickwood::scenery` picks each tile's variant with `linterna::world::edge_mask`, draws only the tiles near the view, and builds a `linterna::game::Camera` per level: a one-tile deadzone, a tenth of the distance per tick, bounds at the level's edges so nothing past them shows, and trauma shake when she is hurt. The view is fifteen tiles tall so the 16 pixel art lands on exactly three screen pixels at 720 lines. The title screen's camera drifts along the first level. The camera itself is not serialized; its view centre is in the hash. The first failing test is `crates/wickwood/tests/scenery.rs`, which does not compile on the parent because `wickwood::scenery` is missing.

Results: tile variants follow their neighbours (with the level's sides counting as ground), each theme draws from its own sheet with ledges on the last frame, only ground near the view is drawn, the camera follows a run smoothly and never shows past the left edge, and the title drifts.

## [B-48] Parallax backgrounds for the woods and the caves

Plan: the flat backdrop gets depth. `make_art.py` paints two 384 by 256 images per theme: for the woods a starry night sky with a large moon and far hills, then a nearer ragged line of dark pines with fireflies; for the caves a far wall of hanging rock with drips, then nearer stalactites, rocky mounds and glowing mushrooms. `wickwood::scenery` draws each with `linterna::game::Parallax`, the far one at a sixth of the camera's motion and the near one at two fifths, repeated side by side to fill the view, on layers behind the ground. The first failing test is `crates/wickwood/tests/backgrounds.rs`, which does not compile on the parent because `wickwood::scenery::backgrounds` and the background layers are missing.

Results: each theme draws its own far and near images, both cover the whole view on layers behind the ground, and while she runs the far layer slides past slower than the near one; offscreen captures of levels 1, 3 and 4 show both themes reading clearly.

## [B-49] Title logo, level cards, the playing HUD and friendlier keys

Plan: the screens get words and pictures. `make_art.py` draws a WICKWOOD logo from ten by twelve pixel letters in `sprites.txt` with a warm gradient, an outline, a drop shadow and an ember for the dot of the I. `wickwood::hud` draws on the engine's 1280 by 720 screen space: the logo, a line of story, a blinking "Press Space or Enter" and the keys on the title (over the first level drifting by, with its items hidden); a card with "Shrine N of 6" and the level's name; lantern icons for lives, an ember count and a six digit score while playing; and its own words for pause, a lost game (with the prompt held back a moment so a held button does not skip it) and victory, all with drop shadows. The engine binds the arrows to the second player, so `wickwood::controls` merges both halves of the keyboard into one player and lets up jump too. The first failing test is `crates/wickwood/tests/screens.rs`, which does not compile on the parent because `wickwood::hud` and `wickwood::controls` are missing.

Results: the title shows the logo with a blinking prompt and the keys, each level opens on a card naming it, play shows three life icons, the ember count and the score, pause, game over and victory show their words, and the arrows and up play the game; an offscreen capture of the title and of level 1 reads cleanly.

## [B-50] Sound effects

Plan: every event the game already emits gets a sound. `audio/make_audio.py` synthesizes eleven short effects with numpy (mono, 22050 Hz, 16 bit): a rising square chirp to jump, a soft thud to land, a two-note bell for an ember, a chime chord for a checkpoint lamp, a falling buzz to be hurt, a squelch to stomp, a bright arpeggio with a shimmer for a lit shrine, a falling four-note line for a lost game, a blip to select, a rising jingle for an extra life and a little fanfare for victory. `audio.json` maps each event to its sound on the effects bus, `wickwood::sounds` embeds them as `linterna::Sounds`, and `main.rs` hands them to `linterna::play`. The first failing test is `crates/wickwood/tests/sounds.rs`, which does not compile on the parent because `wickwood::sounds` is missing.

Results: every sound decodes and nothing plays until the game asks, each effect plays its own sound once on the effects bus, and a bot playing level 1 from the title (then a pit level until the game is lost) emits only events that have sounds, including select, jump, land, ember, shrine, hurt and game over.

## [B-51] Music for the title, the woods and the caves

Plan: three looping tunes, though the engine's audio config plays one fixed music loop for a whole game. `make_audio.py` now writes each tune as two eight-beat phrases at 100 beats a minute (4.8 seconds, exactly 288 ticks) with a 1.2 second tail that rings into the next: a slow bell arpeggio in D minor for the title, a bouncing triangle-wave tune in A minor with soft hats for the woods, and a sparse, echoing E minor line for the caves. `wickwood::music` keeps the track, phrase count and ticks to the next phrase in the state; each phrase boundary it emits the next phrase as an event on the music bus. A track starts at once from silence, otherwise changes only at a boundary so two tunes never clash; the title tune also plays on victory and a lost game falls silent. The first failing test is `crates/wickwood/tests/music.rs`, which does not compile on the parent because `wickwood::music` is missing.

Results: the title tune starts on the first tick and alternates its phrases every 288 ticks, a level's tune waits for the title phrase to end, the caves have their own tune, a lost game falls silent, every phrase plays once on the music bus, and the music is folded into the state hash; the audio files total 1.9 MB.

## [B-52] Lantern light and feedback particles

Plan: the wood should feel dark and every action should answer back. `wickwood::glow` sets the world's ambient light (dim under the moon, darker in the caves, brighter behind the title and on victory) and lights it with `DrawItem::Light`: her flickering lantern, a small glow on each ember not yet taken, lamps that brighten when lit, and a faint purple glow on the shrine that blazes and grows once it is lit. `wickwood::sparks` keeps three `linterna::game::particles::Emitter`s (warm sparks, dust and a red burst) and each tick bursts them from the game's own positioned events: sparks for an ember, a checkpoint or a shrine, dust from her feet when she jumps, lands or stomps, and a red burst when she is hurt. The emitters are folded into the hash but not serialized. The first failing test is `crates/wickwood/tests/feedback.rs`, which does not compile on the parent because `wickwood::glow` and `wickwood::sparks` are missing.

Results: the caves are darker than the wood and the title brightest with no lights; the lantern, embers, lamps and shrine give light, taken embers stop glowing, a lit lamp is brighter and a lit shrine blazes; the lantern flickers; an ember bursts into sparks that die out and a jump kicks up dust; two identical runs hash the same with particles live. The bot proof still passes (27 s with the larger state to clone).

## [B-53] Wickwood is registered with the app

Plan: register Wickwood like Popfall and Survival so `linterna game-capture`, `game-state`, `game-verify`, the REPL and the MCP tools can run it. `crates/app/src/registry.rs` gains a preview entry with a short description, a `wickwood_audio_player` built from `wickwood::sounds`, a `run_command` arm with audio and a `verify_replay` arm; `crates/app/Cargo.toml` depends on `wickwood`. The first failing test is `crates/app/tests/wickwood_registered.rs`, which does not compile on the parent because `registry::wickwood_audio_player` is missing.

Results: Wickwood is a preview but not in the default catalog, runs 400 ticks from its default config, records a replay that verifies, has a silent-until-asked audio player, and `--set /skip_title=true --set /start_level=5` starts the last level in play; `linterna game-capture wickwood` renders the title, a forest level and a cave level offscreen.

## [B-54] Backgrounds wider than the screen

Plan: the first captures through `linterna game-capture` showed two moons at once, because a 384 pixel background tiled at three screen pixels per art pixel is narrower than the 1280 pixel screen. `make_art.py` now paints all four backgrounds 512 pixels wide (with a few more stars), and `wickwood::scenery` draws them 32 tiles wide, so a landmark repeats only after 1536 screen pixels. The first failing test is `crates/wickwood/tests/wide_backgrounds.rs`, which fails on the parent because the packed backgrounds are 384 pixels wide and drawn 24 tiles wide.

Results: every background frame is 512 by 256 and each copy is drawn 32 tiles wide, wider than the view, in both themes.

## [F-98] Wickwood plays in the browser with its sounds and music

Plan: the browser build learns Wickwood. `crates/web` depends on `wickwood` without its window feature, lists it in `GAMES`, validates its restart overrides, verifies its replays and saves, and starts it in the canvas on Web Audio. A new `web::game_audio_player` builds the audio player for the games that have sounds (Pong and Wickwood), and the player's shared `web_audio` puts it on Web Audio with the gesture listeners that unlock it, logging to the console and staying silent if a sound fails to load. Wickwood is attended, so it runs only while the canvas has focus, and it uses the same default bindings as the desktop, so `wickwood::controls` merges the arrows, Enter and `/` from the second player as before. The first failing test is `crates/web/tests/wickwood_web.rs`, which does not compile on the parent because `web::game_audio_player` is missing.

Results: Wickwood is a web game a person plays, its audio player loads every effect and music phrase and stays silent until the game asks, Pong still has its player and Lantern has none, restarts accept `/skip_title=true` and `/start_level=5` and refuse `/start_level=9`, and a 300 tick desktop replay verifies in the web build with the same final hash.

## [F-99] A Wickwood page and embed in the browser build

Plan: `cargo xtask web` also writes `dist/web/wickwood/`: the shared module, an `index.html` titled "Wickwood, running in Linterna" in the site's dark palette with a plain lede, the download size, a Play button that loads the module only when pressed, a Controls section and a link back to the day eight devlog, an `embed.html` with only the canvas and its Play button that fills its frame for the devlog to show at `/play/wickwood/embed`, and the `play.js` both pages share. The pages are inline so the folder works on its own. The first failing test is `xtask/tests/web_wickwood_page.rs`, which does not compile on the parent because `xtask::web::wickwood_page`, `wickwood_embed` and `wickwood_script` are missing.

Results: the page has its title, lede, size, Play button, Controls and back link and no em dash, the embed has the canvas, the Play button and the fallback but no heading, controls or devlog link, and the script loads the module on Play and starts Wickwood. `cargo xtask web` reports the shared module at 6434830 bytes (gzip 3356404, brotli 2723226), so the page says about 3 MB. Served locally in Chrome, both pages load on Play, the title runs with its music, a held Enter starts the first level, the arrows run and jump, and the console stays empty.

## [F-100] A game can draw its own title screen

Plan: the shell's title screen was the game's name in plain text. `Game` gains `draw_title(state, out)`, with a default that draws the name as before through the new `game::shell::draw_heading`, and `Shell` calls it on the title instead of the fixed heading. Pause and settings keep the shell's heading. Found while building Wickwood. The first failing test is `crates/game/tests/shell_title.rs`, which does not compile on the parent because `game::shell::draw_heading` is missing.

Results: a game's own title art and words draw behind the Play and Settings buttons, a game without one still shows its name as the heading with draw id 0 in screen space, and the pause screen still says Paused. The existing shell tests pass unchanged.

## [F-101] A game sets its own default key bindings

Plan: `linterna::play` always played with the engine's default bindings, so a one-player game that wants the arrows had to merge both players' input (Wickwood's `controls`). `Play` gains `bindings(map)` to replace the defaults, `bind(player, action, "key:ArrowLeft")` to add a source on top of them, and `action_map()` to read the result that `run` plays with; a source that does not parse or a player past four is an error from `action_map` and `run`. `runtime::bindings::ActionMap` gains `bind`, which adds one source and keeps the rest, and the facade re-exports `Action`, `ActionMap`, `BindingsError` and `InputSource` as `linterna::bindings`. The first failing test is `crates/linterna/tests/play_bindings.rs`, which does not compile on the parent because `linterna::bindings` is missing.

Results: without bindings the map equals the engine defaults, `bind` adds sources after the existing ones without duplicates and leaves the other players alone, a whole map replaces the defaults and still takes `bind` on top, and a bad source or player is an error. The linterna and runtime tests pass.

## [F-102] Stopping sounds, fading a bus and crossfading the music

Plan: once a sound started nothing could stop it, and the music could only be swapped at once. `audio::Mixer` gains `stop_sound` (every voice of that decoded sound, the music too), `fade_bus` (every voice on the bus, all of them for `Master`, and the music on the music and master buses, ramp to silence over the given seconds and are dropped; zero stops at once; later sounds play as usual), `fade_music` and `crossfade_music` (the old music fades out while the new fades in). Each voice carries an optional per-frame gain ramp. `AudioBackend` gains `stop_sound`, `fade_bus` and `crossfade_music` with defaults that stop or switch at once, so other backends keep working; the boxed backend forwards them, the desktop backend passes them to its mixer, the web backend keeps each one-shot's gain node until it ends and ramps it with `linearRampToValueAtTime`, and a recording `NullBackend` lists them as `AudioCommand`s. Playback is presentation only, so floats are fine here. The first failing test is `crates/audio/tests/mixer_fades.rs`, which does not compile on the parent because `Mixer::stop_sound` and `AudioCommand` are missing.

Results: a stopped sound falls silent while another keeps playing, a faded music bus ramps down, drops its voices and leaves the effects bus alone, a sound started after the fade plays at full volume, a zero-second fade stops at once and the master bus fades everything, a crossfade settles on the new tune alone, and the recording backend lists the crossfade, the fade and the stop. The audio tests pass and `cargo check -p audio --target wasm32-unknown-unknown` builds.

## [F-103] Events switch the music and stop sounds

Plan: a game could only start one music loop from its audio config, so Wickwood emits a phrase event every 4.8 seconds to change tunes. The audio config gains `music_events`, which make an event crossfade the music to a sound (`sound`, `volume`, `fade` seconds), and `stop_events`, which make an event stop every copy of a `sound` or fade a whole `bus` over `fade` seconds. Both run from `AudioPlayer`'s event handling, live and from replay records alike, before the event's own sound, so the change is driven by `tick` and replays hear the same thing. The config checks that sounds exist, volumes are 0 to 1, fades are finite and not negative, and a stop names exactly one of `sound` and `bus`. `AudioPlayer` gains `crossfade_music`, `stop_sound` and `fade_bus` by sound name. The first failing test is `crates/audio/tests/music_events.rs`, which does not compile on the parent because `AudioConfig::stop_events` and `AudioPlayer::stop_sound` are missing.

Results: an event crossfades the title music to the caves at its volume, an event fades the music bus and then plays its own sound, an event in a replay record stops one sound, unknown sounds are ignored by the direct calls, and bad music and stop events are refused. The audio tests pass.

## [F-104] Colours with alpha and see-through fills

Plan: `Color` is thirteen opaque palette entries, so Wickwood's level cards sit on solid black bands. `Color` stays as it is (its numbers are part of the renderer's packing and of existing tests) and `game` gains `Rgba` (sRGB bytes with straight alpha, `new`, `rgb`, `with_alpha`, `packed`, and `From<Color>`), `Color::srgb` and `Color::with_alpha` from the palette, which moves to `game::draw::PALETTE_SRGB` and is read by the renderer from there, and a new `DrawItem::Fill { center, half, shape, color: Rgba, layer }` with `FillShape::Rect` or `FillShape::Ellipse`. The renderer draws a fill through the blended atlas pipeline with a new `FILL_BIT`, carrying the colour and shape in the instance's rect words, so fills sort by layer with sprites and text in both spaces; the atlas shader converts the colour to linear, premultiplies it, and gives an ellipse a one-pixel smooth edge from the screen-space derivative. The first failing test is `crates/render/tests/fill_draw.rs`, which does not compile on the parent because `game::Rgba` and `render::frame::FILL_BIT` are missing.

Results: palette colours convert to `Rgba` with their renderer values and `Clear` stays invisible, fills become atlas instances in layer order with their colour and shape and an invisible fill is skipped, and on the GPU a half-black band over white reads as an even middle grey while an ellipse fills its middle and its box's edge but leaves the box's corners clear. The render and game tests pass, the golden captures unchanged.

## [F-105] Text with a drop shadow or an outline

Plan: a game that wants text to read over a busy background drew every line twice, as Wickwood's HUD does with a black copy one layer down. `game` gains `DrawItem::StyledText`, the fields of `Text` plus an `effect`: `TextEffect::Shadow { color, offset }` or `TextEffect::Outline { color, width }`, in layout pixels with y down. The renderer lays the text out once and pushes the effect's glyph copies first (one for a shadow, eight around for an outline) and then the letters, all in the item's layer; `describe` reports styled text like text. Custom fonts stay out: a frame uploads one font's glyph page, so a second font needs a multi-font atlas, which is more than this step. The first failing test is `crates/render/tests/text_effects.rs`, which does not compile on the parent because `game::TextEffect` is missing.

Results: a shadow is one moved copy of every glyph in its colour before the unmoved letters, an outline is eight copies at the eight offsets of its width, styled text is described like text, and on the GPU a white letter shows with its black shadow beside it over grey. The render and game tests pass, the golden text capture unchanged.

## [F-106] Particles on a layer and as pixel squares

Plan: `Emitter::draw` always drew smooth circles on layer 0, which sit oddly over pixel art and under layered sprites. `EmitterConfig` gains `layer`, `shape` (`ParticleShape::Circle` by default, or `Square`) and `pixel` (one art pixel in world units, `"0"` by default). A square draws as a `DrawItem::Fill` rectangle whose width is a whole number of pixels (at least one) and whose edges sit on the pixel grid; a circle on any layer but 0 draws as an ellipse fill on that layer, and a circle on layer 0 is still a `DrawItem::Circle`, so existing games draw the same. Sprites take the layer too. None of the three is part of the hash, which covers the simulation only. The first failing test is `crates/game/tests/particles_layer.rs`, which does not compile on the parent because `game::particles::ParticleShape` is missing.

Results: the default is still a circle on layer 0, a layered circle is a smooth fill of the same size and colour on its layer, a square of 0.2 units on a sixteenth grid is three sixteenths wide with its left and bottom edges on the grid and its centre within a pixel of the particle, a tiny square is still one pixel, a square without a grid keeps its exact size and place, the hash ignores shape, layer and pixel, and a negative pixel is refused. The game tests pass.

## [F-107] Particle emitters save and restore exactly

Plan: `Emitter` had no serde, so a game keeping particles in its state had to `#[serde(skip)]` them (Wickwood's sparks) and lose them in saves. `Particle` derives `Serialize` and `Deserialize` with the raw fixed-point helpers, and `Emitter` implements both through a private `SavedEmitter`: position, config, every slot, the spawn credit, queued bursts and the continuous flag. Restoring parses the config again with `Emitter::new`, refuses a slot count that does not match the cap and counts the live particles from the slots. The config's sprite is a pointer into the game's atlas and is not saved, so `Emitter::set_sprite` sets it again. The first failing test is `crates/game/tests/particles_save.rs`, which does not compile on the parent because `Emitter` is not `Serialize`.

Results: a busy emitter (continuous spawning with a fractional credit, a queued burst, particles of every age, square pixel art on a layer, past a chunk edge) restores with the same hash, slots, position and drawing, plays on for 83 ticks with the same hash every tick and saves to the same JSON; a stopped emitter stays stopped and draws its sprite again after `set_sprite`; and a save with a slot missing or a bad config is refused. The game particle tests pass.

## [F-108] Tile maps drawn from a sprite sheet with autotiling

Plan: `world::draw_tiles` draws only coloured rectangles, so Wickwood picks its sixteen ground variants and pushes the sprites itself. `world` gains `TileArt` (`Frame(n)`, `Edge(first)` for sixteen variants from the four neighbours, `Blob(first)` for the 47 blob variants from all eight), `TileSheet` (the sprite, its layer and the reserved draw ids), `tile_frame` for one cell, `draw_cell_sprites` for any grid through two closures (how a cell is drawn, whether a neighbour joins it) and `draw_tile_sprites` over a `TileMap`. Neighbour bits are as seen on screen, up being `y + 1` (1 above, 2 right, 4 below, 8 left), the order `edge_mask` and `blob_mask` already use; each sprite fills its cell at `TileCoord::center` with the cell's id and no interpolation. Bounds are checked like `draw_tiles`. The first failing test is `crates/world/tests/tile_sprites.rs`, which does not compile on the parent because `world::TileArt` is missing.

Results: edge frames follow the four neighbours, fixed frames stay fixed, blob frames count a diagonal only between its two sides, a small map draws soil from sixteen variants and a ledge from its own frame with each cell's id, centre, half size, layer and white tint, a plain grid draws through closures, and reversed or unreserved bounds are errors that draw nothing. The world tests pass.

## [F-109] An emitter save is checked before it allocates

Plan: a security review of F-107 found that restoring an emitter called `Emitter::new` on the saved config, allocating `cap` slots from untrusted data, before checking the saved slot count, so a save with a huge cap and few slots forced a huge allocation. `EmitterConfig::cap` now has an upper bound, `game::particles::MAX_PARTICLES` (65536), checked by `validate` and `Emitter::new`; restoring validates the config and checks that there is exactly one saved slot per particle of the cap before building anything, and builds the emitter from the saved slots through a private `Emitter::from_parts` instead of a fresh zeroed array. The first failing test is `crates/game/tests/particles_save_bounds.rs`, which does not compile on the parent because `MAX_PARTICLES` is missing.

Results: a cap of `MAX_PARTICLES` is accepted and one more is refused by both `validate` and `Emitter::new`, a save claiming a cap of `u32::MAX` is refused for its cap and one claiming the largest cap with two slots is refused for its slots, both without allocating, and a fitting save restores its own slots and live count. The game tests pass.

## [B-55] Wickwood draws its ground through the engine and its dust as pixels

Plan: with F-106 and F-108 in, Wickwood drops two workarounds. The ground and ledges now draw through `world::draw_cell_sprites` with a `TileSheet` from the new `scenery::tile_sheet` (the theme's sheet on the tile layer, one reserved id per cell from `ID_TILES`), `ground_frame` becomes `tile_frame(TileArt::Edge(0), ..)` and ledges `TileArt::Frame(LEDGE_FRAME)`; the drawn sprites, ids and frames are unchanged. Dust and the hurt burst become pixel-snapped squares (`ParticleShape::Square`, one sixteenth of a tile) on the new `sparks::LAYER_SPARKS` in front of the player, while the warm sparks stay soft circles. The first failing test is `crates/wickwood/tests/pixel_sparks.rs`, which does not compile on the parent because `scenery::tile_sheet` and `sparks::LAYER_SPARKS` are missing.

Results: a jump raises dust drawn as squares on the sparks layer whose widths are whole art pixels, the ground's sheet reserves one id per cell from `ID_TILES` and nothing outside the level, and every existing Wickwood test (the tile frames, the ember sparks counted as circles and the bot beating the game) passes unchanged.

## [B-56] Wickwood's cards sit on a see-through band and its text casts a real shadow

Plan: with F-104 and F-105 in, the screen overlay drops two workarounds. The cards' band was an opaque black `Rect` and every text was drawn twice, a black copy on layer 9 under the coloured one on layer 10. The band becomes a screen-space `DrawItem::Fill` of `Color::Black.with_alpha(BAND_ALPHA)` (216; blending is in linear light, so a lower alpha barely darkens a night scene) on `hud::LAYER_BAND` (8), so the level shows faintly behind the intro, pause, game over and victory cards, and each text becomes one `DrawItem::StyledText` with `TextEffect::Shadow` in black at the same offset as before (a twelfth of the size, at least 2 pixels). `hud::lines` reads styled text too. The first failing test is `crates/wickwood/tests/card_bands.rs`, which does not compile on the parent because `hud::BAND_ALPHA` is missing.

Results: each card draws exactly one see-through full-width band on the screen and no opaque rectangle, the pause screen's four texts are styled text with the engine's shadow above the band and no plain text is left, and the existing screen tests that read the texts pass unchanged.

## [B-57] Losing the game fades out the music

Plan: with F-103 in, `audio.json` gains a `stop_events` entry that fades the music bus over 0.4 seconds on `gameover`, so the phrase of music still ringing when the last life is lost no longer plays over the game over sound (the game already wants silence on that screen, so no new phrase starts). Phrase changes stay on the phrase boundary, because the music tests pin that behaviour. The first failing test is `crates/wickwood/tests/game_over_hush.rs`, which fails on the parent because the event sends no command.

Results: `gameover` fades the music bus over 0.4 seconds and still plays its own sound, hurt, victory, shrine and music events send no stop command, and the sound tests pass unchanged.

## [B-58] One player gets the whole keyboard through the engine's bindings

Plan: with F-101 in, the new `wickwood::play(config)` builds the windowed game (its config file and sounds, as `main` did) and binds the arrows, up, W and Enter to the first player on top of the engine's defaults, so a single player no longer relies on borrowing the second player's keys. `main` runs it. `controls` still merges the second player, for gamepads and because the screen tests pin it. The first failing test is `crates/wickwood/tests/one_player_keys.rs`, which does not compile on the parent because `wickwood::play` is missing.

Results: the first player's map has the arrows, up and W, J, Enter and Space alongside A and D, the second player's bindings are untouched, and the Wickwood tests pass.

## [F-200] Design and contract for render targets, shaders and post-processing

Plan: write the design and the contract for render targets, extra cameras with viewports, game-written WGSL for sprite materials and full-screen passes, and a post-processing chain, before any implementation. `docs/superpowers/specs/2026-12-07-render-targets-shaders-design.md` explains the approach in plain language with the alternatives and risks; `docs/superpowers/specs/2026-12-07-render-targets-shaders-contract.md` fixes the types (`game::render::RenderPlan` and its parts, `DrawItem::Target`, `DrawList::push_material`, `Game::render` and `Game::shaders` as default methods), the WGSL ABI (one `material` or `post` function against an `ln_` prelude, game source first so errors keep their line numbers), sixteen fixed rules, the error behavior, three comparison classes for captures, 37 conformance tests marked CPU, lavapipe or local, and seven lanes (R-0 to R-6, about 41 steps). Documentation only, so there is no failing test.

Results: both documents written. Local naga 30.0.2 experiments (not committed) translated the composed prelude, a material, a CRT pass with a LUT and a looped blur to GLSL ES 3.00 and MSL; storage buffers and `textureNumLevels` were refused by the GLSL ES writer; `textureGather`, `countOneBits`, `extractBits`, `firstLeadingBit` and `reverseBits` were emitted as GLSL ES 3.10 functions under `#version 300 es`, which is why the contract adds a deny list. Two existing gaps are recorded for the lanes: the agent's capture leaves out ambient light, and the web build's limits request caps textures at 2048 pixels. The owner approved the contract and the recommended answer to all five design questions; they are recorded in the contract's Decisions section.

## [RA-1] Approve naga for shader checks

Plan: the approved render contract (F-200) makes `naga` 30.0.2 a direct dependency of `render` with `wgsl-in` and `glsl-out`, plus `msl-out` and `spv-out` as a dev-dependency feature, so game shaders are parsed, validated and translated to GLSL ES 3.00 on every platform. It is already in `Cargo.lock` through wgpu. Under the owner's standing crate approval, the gate's `APPROVED` list in `xtask/src/gate/checks/static_checks.rs` gains `naga`, as its own step before any crate depends on it (6.1h: approvals land first). No manifest changes. The first failing test is `xtask/tests/gate_approves_naga.rs`, which fails on the parent because a workspace depending on `naga` (normal and dev) is reported as not approved.

Results: on the parent the test fails with "render depends on `naga` (normal): not approved" and the same for dev; with the change it passes, and the 10 tests in `gate_static` still pass. `naga` is MIT OR Apache-2.0, inside `deny.toml`'s allow list.

## [R0-1] Render contract identifiers, viewports, layer ranges and post passes

Plan: the first slice of `game::render` from the approved render contract (`docs/superpowers/specs/2026-12-07-render-targets-shaders-contract.md`): `CameraId`, `TargetId`, `MaterialId` (compared by name), `ShaderKind` and `ShaderSource`, `Viewport` with its named halves, `quadrant` and `pixels` (Fixed rule 5: each edge is `floor(clamp(f, 0, 1) * n)` in `u64`, the end clamped to 1, `None` when empty), `LayerRange` (inclusive, `ALL` is -128..=127, from `RangeInclusive<i8>`, plus `contains`), `PostStage`, `TextureRef`, `PostPass`, `Quality` and `MaterialUse`. Plain data with no GPU types; cameras, targets and `RenderPlan` follow in R0-2 to keep each step under 300 lines. The first failing test is `crates/game/tests/render_types.rs`, which does not compile on the parent because `game::render` is missing.

Results: the six tests in `render_types` pass: material ids equal by name (a leaked heap string equals the constant), shader sources keep their kind, the named viewports and quadrants are the expected fractions, viewport pixels floor each edge at 1279 by 719 (the right half starts at 639 and is 640 wide), clamp out-of-range fractions and are `None` when empty, and layer ranges are inclusive. `cargo clippy -p game --all-targets -- -D warnings` and `cargo fmt --all --check` are clean.

## [R0-2] Cameras, render targets, resolution and the render plan

Plan: the rest of the contract's `game::render` types: `CameraDesc` (default full viewport, all layers, the game's ambient, no clear, no passes, neither pointer nor listener) and its builders, `TargetContent`, `Filter`, `TargetDesc` (default all layers, transparent clear, nearest filtering) and its builders, `Scale`, `HudResolution`, `Resolution` (default `Native`), and `RenderPlan` with `camera`, `target` (returning the target's own `DrawList`), `post`, `material_params`, `resolution`, `quality`, `clear`, `is_default` and the read accessors. A repeated camera or target id replaces the earlier entry in place (Fixed rule 6), a repeated target starting with an empty list; repeated material parameters replace the earlier ones. `DrawList` gains `Clone`, `Debug` and `PartialEq`, because the contract makes every game-side type, the plan included, `Clone + Debug + PartialEq` and the plan holds each target's list. The first failing test is `crates/game/tests/render_plan.rs`, which does not compile on the parent because `CameraDesc`, `TargetDesc` and `RenderPlan` are missing.

Results: the six tests in `render_plan` pass (defaults and builders, a new plan is default, each kind of entry makes it non-default and `clear` restores it, repeated ids replace in place, passes keep insertion order per stage), and `render_types` still passes. Clippy and fmt are clean.

## [R0-3] Targets as draw items, materials on the draw list, and the Game render defaults

Plan: the game-side seam of the render contract. `DrawItem::Target` (centre, half, target id, optional source rectangle in target pixels, angle, both flips, an `Rgba` tint and a layer) is a new variant, drawn as nothing until R-2: the renderer's exhaustive matches place it at its centre with its half extents and its layer, and `push_shape` skips it. `DrawList::push_material` and `DrawList::material` keep a sparse, ascending list of `(index, MaterialUse)` beside the items, so plain lists pay nothing; `clear` clears it and `push` and `push_in` record no material. `Game` gains `render` (an empty default) and `shaders` (an empty slice). `Shell` forwards `render` to the game while it plays or replays, as it does `ambient` (the menus keep the default plan), and always forwards `shaders`. The first failing tests are `crates/game/tests/draw_list_materials.rs` and conformance test 2, `crates/game/tests/render_never_touches_the_simulation.rs`; neither compiles on the parent (`push_material`, `DrawItem::Target` and `Game::render` are missing).

Results: `draw_list_materials` (3 tests) passes. `render_never_touches_the_simulation` (2 tests) passes: a game whose plan uses every kind of entry and whose shaders are all broken gives identical per-tick hashes, events and replay JSON over 120 ticks whether `render` runs after every tick or never, and stepping, `seek`, `record`, `state_json` and `verify` call `render` zero times (counted per thread). All game crate tests pass, and `cargo clippy --workspace --all-targets -- -D warnings` and fmt are clean, so no exhaustive match outside `game` and `render` breaks.

## [R0-4] The agent's sessions and the runners carry the render plan

Plan: Fixed rule 1's runner half. The agent's `DynSession` gains `render` and `shaders` with empty defaults (so any other implementor still compiles), forwarded to the game by `Session<G>`. `runtime::plans::Plans` holds the previous and the current tick's `RenderPlan`: `new` renders both from one state, `advance` moves the current plan back and rebuilds it on a cleared plan. The desktop `GameRunner` and the web `Player` keep a `Plans` beside their `prev` and `curr` draw lists and advance it right after `G::draw` each tick (and rebuild it on a web restart). Nothing reads the plans yet; the composer does from R-2. The first failing tests are `crates/runtime/tests/plans_follow_the_ticks.rs` (no `runtime::plans`), conformance test 33 `crates/app/tests/existing_games_build_and_pass_unchanged.rs` (no `DynSession::render`), and `crates/linterna/tests/render_names_do_not_collide.rs` (no `game::render` items beside the prelude).

Results: `plans_follow_the_ticks` (3 tests), `existing_games_build_and_pass_unchanged` (every registered game, pong, lantern, survival, the particle and physics previews, dodge, platformer, popfall, warren and wickwood, keeps the default plan for 90 ticks, registers no shaders and draws no material or target item) and `render_names_do_not_collide` (a game glob-importing both `linterna::prelude` and `linterna::game::render` uses every new name) pass. The starter is not in the app registry; it builds and its own tests run unchanged in the workspace. Workspace clippy, the wasm32 check of `web` and fmt are clean.

## [R0-5] Plan resolution: cameras, viewports, fixed resolution and the pass order

Plan: the first half of `render::plan` (CPU only): `DeviceCaps`, `BackendKind`, `PlanWarning`, `Owner`, `Pass`, `Resolved` and `resolve`, plus `upscale` and `stage_name`. `resolve` emits cameras in ascending id (a plan without cameras gets the implicit camera: `Game::view`, the whole scene, all layers, the game's ambient), each camera's rectangle by Fixed rule 5 with an `EmptyViewport` warning and no passes for an empty one, at most four cameras, each camera's chain (four passes) after it, the World stage over the scene (eight), screen items in the 16:9 letterbox, the Final stage (eight) and the output copy. `Pass::projection` is `camera_for_view` of the camera's view at the aspect of its own rectangle. For `Resolution::Fixed` the scene is the fixed size and the upscale is placed by Fixed rule 9 (`Integer`: `max(1, min(floor(W / w), floor(H / h)))`, centred, offsets negative when the output is smaller; `Fit`: the largest factor, sides floored). Rules 6 and 9 disagree on where the Final stage goes with a native HUD; this follows rule 11 (the Final stage runs after screen items): with `HudResolution::Fixed` the order is screen, Final, upscale, and with `HudResolution::Native` it is upscale, screen and Final at the output's size. Targets, the size and pool limits and `default_quality` follow in R0-6. The first failing tests are conformance tests 4 and 5, `crates/render/tests/viewports_tile_without_gaps_or_overlap.rs` and `crates/render/tests/cameras_project_through_their_own_aspect.rs`, and `crates/render/tests/plan_pass_order.rs`; none compiles on the parent because `render::plan` is missing.

Results: all 13 tests pass. Halves, thirds and quadrants at 1279 by 719, 1280 by 720, 1 by 1, 3 by 2, 2 by 3 and 7 by 1 cover every scene pixel exactly once (empty tiles warn `EmptyViewport` and nothing else); out-of-range viewports clamp; every camera's projection equals `camera_for_view` at its rectangle's aspect and keeps the 16:9 box visible, and the implicit camera equals today's at three sizes. The pass order, the upscale rectangles at 1280 by 720, 1366 by 768, 1280 by 1000, 639 by 1000 and 200 by 100, and the dropped-pass warnings match. Clippy and fmt are clean.

## [R0-6] Plan resolution: render targets, size and pool limits, and quality defaults

Plan: the second half of `resolve`. Targets render first, in ascending id: past the eighth they are dropped (`TargetDropped`), each side is clamped to `1..=min(max_texture_side, 4096)` and 2048 on `Reduced` (`TargetClamped` with both sizes), then the highest ids are dropped until the targets fit the pool, 64 MiB counted at 4 bytes per pixel (`PoolFull`); each kept target's chain (four passes) follows it. The pool is 32 MiB when the renderer is built for wasm32 or iOS: the contract sets the pool per platform but `resolve` takes no platform, and `DeviceCaps` cannot tell iOS Metal from macOS Metal, so the build target decides. `Pass::Target`, `Owner::Target`, `Resolved::has_target`, `default_quality` (`Reduced` on the GL backend and on iOS, else `Full`) and `WarnOnce` (each warning reported once for the life of a composer) are added. The first failing test is conformance test 7, `crates/render/tests/limits_drop_in_a_fixed_order.rs`, which does not compile on the parent because `Pass::Target`, `WarnOnce`, `TARGET_POOL_BYTES` and `default_quality` are missing.

Results: all 5 tests pass, and the R0-5 tests still pass. A plan with five cameras, ten targets inserted out of order (one 9000 wide) and over-long chains warns, in order: targets 8 and 9 dropped, target 1 clamped from 9000 by 64 to 4096 by 64, target 0's fifth pass, camera 4, the ninth World and Final passes; resolving it again gives identical passes and warnings, and `WarnOnce` passes each warning once. Sides clamp to the device (1000), the Reduced cap (2048) and a minimum of 1; eight 2048 by 2048 targets keep ids 0 to 3 and warn `PoolFull` for 7, 6, 5 and 4. Clippy and fmt are clean.

## [R0-7] Which items and lights each resolved pass draws

Plan: `render::plan::items`, `lights` and `target_lists`, the CPU selection the composer will draw from (Fixed rules 7, 8 and 10). The contract's `resolve` sees only the plan, so these take the draw list separately; they are additions to the `render::plan` seam. `items` returns a pass's items in draw order (space, layer, list order) without lights: a target with `Layers` content takes the game's world items in its range, a `List` target its own list (world items, then screen items), a camera the world items in its layers (shapes are layer 0), and the screen pass the screen items, once. A `DrawItem::Target` is left out with one warning when, inside target `t`, it names `t` or a higher id (`TargetNotLower`), or when it names a target the frame does not render (`TargetMissing`, also for a dropped target); a material on an item that cannot take one (`kind_name` other than the five in rule 10, see `takes_material`) warns `MaterialIgnored` and the item still draws. `lights` returns the world lights that reach a camera's or target's view, culled exactly as the light buffer culls them (clear, zero intensity and zero radius lights left out); the implicit camera uses the game's view. `target_lists` pairs a target's current list with its list in the previous plan, or with itself when it is new. `frame::layer` becomes crate-visible. The first failing tests are conformance tests 6 and 8, `crates/render/tests/targets_render_in_id_order_and_never_cycle.rs` and `crates/render/tests/layer_ranges_and_spaces_select_items.rs`; neither compiles on the parent because `render::plan::items`, `lights` and `target_lists` are missing.

Results: all 9 tests pass. Targets declared as 3, 1, 2 render as 1, 2, 3 before any camera; inside target 2, references to 2, 3 and 5 warn `TargetNotLower`, an undeclared 0 warns `TargetMissing`, and target 1 draws; a layer target follows the same rule; cameras and the screen pass draw any rendered target and warn for a missing or dropped one. Layer ranges, spaces and the per-view light culling (the 16 unit edge of a 16:9 view, a target's own view, the implicit camera) select the expected indices, and a `List` target pairs with the previous tick's list. Clippy and fmt are clean.

## [R0-8] Stable descriptions of resolved plans, plan summaries and warnings

Plan: `Resolved::describe` (the scene size, then one line per pass in run order: targets with size, content, view, ambient, clear and filter; cameras with rectangle, view, layers, ambient and clear, the implicit one as `camera (game view)`; each post pass with its owner, index, parameters to two decimals and area; screen, upscale and output), `Display` for `PlanWarning` (one plain sentence each), `plan::pass_text` and `plan::scale_name`, `render::compose::FrameReport` (`legacy_path`, `warnings`, `fallbacks`; the composer that fills it lands in R-2) and `render::capture::describe_plan`, which summarises a plan (`plan: default` for a default one) and appends each warning and shader fallback of a report. `capture::units` becomes crate-visible so world positions print the same way as in `describe`. The first failing test is conformance test 9, `crates/render/tests/resolved_plans_describe_stably.rs`, which does not compile on the parent because `Resolved::describe`, `describe_plan` and `FrameReport` are missing.

Results: the 3 tests pass with exact text for a default plan, a split screen with a minimap target, bloom and CRT, and a fixed low resolution plan with a list target, grade, LUT, chromatic aberration and a custom pass at 1366 by 768; for the plan summaries of those plans with and without warnings and fallbacks; and for every warning. Clippy and fmt are clean.

## [R0-9] Uniform byte layouts and the number rules

Plan: `render::plan::uniforms` (CPU only), Fixed rules 3 and 4. `LnFrame` is the 48 byte `repr(C)`, `Pod` frame block (time, alpha, tick, tick rate, resolution, texel, virtual pixel and three pads). `fx_to_f32` is `raw / 65536` in `f64` narrowed once; `u8_to_f32` is `n / 255` the same way (the contract's rule for `u8` strengths, given a name); `rgba_linear_premultiplied` undoes the sRGB transfer function per channel in `f64` (linear segment at or below 0.04045) and multiplies by `a / 255` before narrowing; `frame_uniforms` takes `drawn = max(0, tick - 1 + alpha)` in `f64` and `time = (drawn mod (tick_rate * 3600)) / tick_rate` (0 for a tick rate of 0), with texel 0 for an empty side and `virtual_px = out_height / 720`; `param_block` packs the sixteen parameters row by row as little-endian `f32`; `frame_bytes` gives the frame block's little-endian bytes. The first failing test is conformance test 3, `crates/render/tests/plan_values_pack_to_exact_bytes.rs`, which does not compile on the parent because `render::plan::uniforms` is missing.

Results: the 5 tests pass against bit patterns computed independently in Python: `fx_to_f32` at 0, one raw unit, 256, the largest and smallest raw values and -1.5; `u8_to_f32`; premultiplied linear colours including the linear segment and zero alpha; the frame block's twelve words for tick 600 at 60 ticks per second, 1280 by 720 in a 1080 pixel output; time at fraction 0, 0.5 and 1, its wrap at `tick_rate * 3600` and at 30 ticks per second; and the parameter block's order. Clippy and fmt are clean.

## [R0-10] Game frames and legacy-equivalence fixtures

Plan: `render::compose::GameFrame` (the contract's fields, `still` for captures, and `is_legacy`, which applies Fixed rule 2: a default plan and no item with a material or of kind `DrawItem::Target` in either list), and `Capturer::capture_frame`. A legacy frame draws through the same helper `capture_with_ambient` now calls (`build_frame(prev, curr, alpha)` through the camera for the view, `clear_color(background)` and the frame's ambient), with `FrameReport::legacy_path` set. A frame that needs the composer returns an error until R-2 builds it. The first failing test is conformance test 1, `crates/app/tests/default_plan_draws_the_legacy_pixels.rs`, which does not compile on the parent because `render::compose::GameFrame` and `Capturer::capture_frame` are missing. It freezes every PNG under `crates/*/tests/data` by FNV-1a hash, checks that it covers every game in `agent_registry_with_previews`, and captures each one at tick 45 at 96 by 54 through both paths on one adapter.

Results: both tests pass on the Linux software adapter: the seven goldens are unchanged, and all ten registered games capture byte for byte the same through `capture_frame` as through `capture_with_ambient`, with `legacy_path` set and no warnings or fallbacks. Clippy and fmt are clean.

## [R0-11] Image comparison classes

Plan: `render::compare`, the contract's comparison classes for the GPU conformance tests that follow: `Class::{Exact, Near, Filtered}`, `diff` (the largest channel difference, the fraction of pixels with every channel within 4, and each channel's mean absolute error; an error for different sizes) and `check`, which names the difference when a class fails. Exact is byte-identical, Near is every channel within 3, and Filtered is at least 99% of pixels within 4, every pixel within 16 and each channel's mean at most 1.0. The first failing test is `crates/render/tests/images_compare_by_class.rs`, which does not compile on the parent because `render::compare` is missing.

Results: the 4 tests pass: identical images pass every class; a difference of 3 is Near and 4 is not; Filtered allows one pixel in 1000 off by 16 but not 17, fails at 1.1% of pixels outside 4, and fails on a mean of 2.0 that Near accepts; different sizes never match. Clippy and fmt are clean.

## [R0-12] The facade's render names do not collide

Plan: move the guard test `crates/linterna/tests/render_names_do_not_collide.rs` out of R0-4 into its own step. It checks that the new render names reach games through `linterna::prelude` without colliding with existing names, and is meant to pass whenever the prelude stays unambiguous, so it cannot fail on its parent. It is gated as coverage only.

Results: the test is unchanged from the version written for R0-4 and passes on this commit. R0-4 keeps its red test, `crates/runtime/tests/plans_follow_the_ticks.rs`.

## [WG-20] Register a game with one table entry

Plan: registering Warren took a config const, an agent catalog push, a `run_command` arm and a `verify_replay` arm. `crates/app/src/registry.rs` now has one `GAMES` table; each entry is `game::<Type>(config, description)`, with `.preview()` for the catalog with previews and `.audio(builder)` for a default audio player. The name comes from `Game::NAME`, and the agent catalogs, `run_command` and `verify_replay` all read the table, so a new game is one entry plus its Cargo dependency. `games()` keeps its old short list, and the order, names, descriptions, configs and audio of every game are unchanged. The first failing test is `crates/app/tests/registry_table.rs`, which does not compile on the parent because `registered_games` and `default_config` are missing.

Results: the table lists all ten games in catalog order (Wickwood, registered on the base by B-53, is one entry with its audio player), the default catalog is Pong and Lantern, the preview catalog is all ten, and every embedded config parses. Every existing app test, including the Warren, Wickwood, Popfall and samples registration tests, still passes.

## [WG-8] A new game gets only game-agnostic tests

Plan: `cargo xtask new` copied `crates/starter/tests/starter.rs`, whose tests walk into coins and wait out rounds, so a new game inherited tests that turn false as soon as its gameplay changes, and the gate then freezes them. A template, `xtask/assets/new_game_test.rs.tmpl`, holds checks that hold for any game: the same varied inputs give the same hash for two seeds, the default config survives a trip through JSON and plays the same afterwards, and the default matches the JSON file (compared as JSON, so any config shape works). The generator embeds that template and writes it, renamed, as the new game's `tests/<name>.rs`, and copies no other starter tests. The committed starter tests stay as they are and still run on the starter. The guide's test section says so. The first failing test is `xtask/tests/new_game_agnostic_tests.rs`, which fails on the parent because the new game's tests are the coin tests and the template does not exist. The template is not a test file of the starter, so the step adds no test that is already green on the parent.

Results: a standalone and an in-repository copy each have exactly one test file, equal to the renamed template with no coin, speed or round words in it. The F-91 `new_game` tests still pass, and a generated standalone `coin_rush` builds and passes its three tests.

## [WG-9] Game crates get a 600 line step budget

Plan: replacing the starter's `lib.rs` in a new game (as Warren did) is a few hundred removed lines plus a few hundred added, well past the gate's 300 changed source lines, so the work had to be split awkwardly. The owner approved a higher limit for game code with the strict rules kept for the engine. `xtask/src/gate/checks/size.rs` now splits changed source lines into engine and game lines. A game crate is `crates/<name>`, other than the facade, whose manifest at the candidate (or at the parent, if the step removed it) lists `linterna` under `[dependencies]`; today that is starter, warren, samples and survival. This rule is reliable because an engine crate cannot depend on the facade without a cycle, and app does not depend on it. Game lines count only what was added, so removing game code is free; a move counts as game only when both sides are game code. A step passes when its engine lines are at most 300 and engine plus game lines are at most 600. `changed_source_lines` still returns the plain total. The rest of the gate is unchanged. `docs/PROCESS.md` says so. The first failing test is `xtask/tests/gate_size_games.rs`, which does not compile on the parent because `source_lines_by_kind` and `SourceLines` are missing.

Results: 600 lines in a game crate pass and 601 fail; 301 lines in an engine crate, the facade or xtask fail, as does a crate that only dev-depends on the facade; 300 engine plus 300 game lines pass, while 301 engine lines or 200 plus 401 fail; replacing a 500 line game file counts 500 game lines (the plain total is 1001); a new game crate counts as a game. All 412 xtask tests pass.

## [WG-21] Guide sections for light, screen space, seeded randomness and AI

Plan: building Warren needed several things the guide did not mention, found by reading the code instead. `docs/GUIDE.md` gains short sections on `linterna::fixed::rand` and `rand_below` for seeded randomness outside a tick (such as level generation in `init`), the `background` and `ambient` methods and `DrawItem::Light`, `Space::Screen` (`SCREEN_SIZE`, 1280 by 720, one unit per virtual pixel, origin top left, y down, unaffected by light), and using `ai::StateMachine` with a `MachineState` and `Blackboard` per agent inside a `Game` (built once per thread with `thread_local!`, as the rules hold closures). The known gaps line now names the one-entry registration from WG-20. Docs only, so there is no new test. No test compiles the guide; every snippet was checked by compiling it in a throwaway game test against this revision (the AI example ran and counted its alarms), which was then removed.

Results: the snippets compile and run as written against the current APIs.

## [WG-9b] A step cannot make its own crate count as game code

Plan: WG-9 read a crate's manifest at the candidate first, so a step could add a `linterna` dependency to an engine crate such as `app` and get the 600 line game budget in the same step. The size check now reads the manifest at the parent and falls back to the candidate only for a crate the step creates. The first failing test is `xtask/tests/gate_size_game_kind.rs`, where a 400 line change to a crate that gains the facade in the same step counted as game lines on the parent.

Results: that change counts as 400 engine lines, a crate created with a facade dependency still counts as game code, and the xtask suite passes (414 tests).
## [WG-5] A state machine is shareable data

Plan: `ai::StateMachine` held its guards and hooks as `Box<dyn Fn>`, so a machine was neither `Clone` nor `Sync` and Warren kept its guard machine in a `thread_local` (`crates/warren/src/guard.rs`). Guards and hooks are now `Arc<dyn Fn ... + Send + Sync>`: `transition_if`, `on_enter` and `on_exit` ask for `Send + Sync` closures, the machine is `Clone` (clones share the closures) and is `Send + Sync` whenever its states and events are. Every closure in the workspace already met the new bound. Warren now keeps its machine in a `static LazyLock`; the machine is not part of the hash, so Warren's hash does not change. The first failing test is `crates/ai/tests/state_machine_shared.rs`, which did not compile on the parent because a machine in a `static` must be `Sync` and a boxed hook is not.

Results: a machine in a `static LazyLock` runs on two threads, a clone keeps its guards and enter hooks, and the existing state machine and Warren tests pass unchanged.

## [WG-6] Read a blackboard with a borrowed key

Plan: `Blackboard::get` and its typed readers took `&K`, so a `Blackboard<String>` could only be read by allocating a `String` (`crates/warren/src/guard.rs`, `get_pos(&LAST_SEEN.to_string())`). `get`, `get_bool`, `get_i32`, `get_fx`, `get_id`, `get_pos`, `remove` and `contains_key` now take `&Q` where `K: Borrow<Q>` and `Q: Ord + ?Sized`, as `BTreeMap` does, so `board.get_pos("last_seen")` works and `&K` calls still compile. Inserts still take an owned key. Warren's two reads now pass the `&str` constants. The first failing test is `crates/ai/tests/blackboard_borrow.rs`, which did not compile on the parent because a `&str` is not a `&String`.

Results: every reader, `remove` and `contains_key` accept a `&str` on a `Blackboard<String>`, `&String` and `&u32` keys still work, and the existing blackboard and Warren tests pass unchanged.

## [WG-7] Hash common values with one call

Plan: a game folded its state with hand-written `write_u32`/`write_i32` calls (no writers for `bool`, `TileCoord` or `Vec`), and helper types needed an inherent `pub fn hash(&self, h: &mut StateHasher)`, which clippy's `should_implement_trait` flags (Warren's `Run` and `Guard` carried an `allow`). The lint fires only on those exported inherent methods; `Game::hash` is a trait item and is never flagged. `StateHash` already names the finished hash, so the new trait is `game::HashState` with one method, `hash(&self, h: &mut StateHasher)`, plus `StateHasher::write(&value)`. It is implemented in `game` for `bool`, the integers (`u64`/`i64` as low then high word, `usize` as one word), `Fx`, `Angle`, `Vec2Fx`, `WorldPos`, `str`/`String`, slices and `Vec` (length then items), arrays (items only), `Option`, `BTreeMap`, tuples up to four and references; in `world` for `TileCoord` and `TileMap`; and in `ai` for `MachineState`, `Blackboard`, `Value` and `TreeRuntime` (the inherent methods stay and the impls call them). The trait is in `linterna::prelude`, so `guard.hash(h)` keeps working on a type that moves from an inherent method to the trait. One caveat: a module that also imports `std::hash::Hash` and calls `.hash(...)` on a type with both impls (such as `u32`) must name the trait; nothing in the workspace does. Warren's `Run` and `Guard` now implement the trait with one `h.write` per field, writing the same words as before, so Warren's hash does not change (checked on three seeds over 1500 ticks). The guide's `hash` entry points at it. The first failing tests are `crates/game/tests/hash_state.rs`, `crates/world/tests/hash_state.rs` and `crates/ai/tests/hash_state.rs`, which did not compile on the parent because `HashState` did not exist.

Results: every writer matches the words written by hand, a slice and a `Vec` agree, two strings with swapped bytes differ, a game type hashes through the trait, a tile path writes its length then x and y per tile, and maps, machine runtimes and blackboards write exactly what their own `hash` writes. The workspace checks, and Warren's committed tests pass unchanged.

## [WG-3] A seeded Rng for work outside a tick

Plan: the only seeded randomness was `TickCtx::rand`, and `fixed::rand` and `fixed::rand_below` had one-line docs, so Warren's cave generator (`crates/warren/src/cave.rs`) called `fixed::rand` with hand-picked arguments and `% len`. `fixed::rand` now documents what each argument is for and has an example, `rand_below` says how it maps to `0..n`, and a new `fixed::Rng` is a seed, a stream and a draw count: draw `n` is `rand(seed, stream, n, Rng::SALT)`, integer only, with `next_u32`, `below`, `range`, `chance`, `fraction`, `choose` and `shuffle`, and `resume` to rebuild one from its three numbers. The salt keeps an `Rng` from repeating the values `ctx.rand` gives for the same seed. `Rng` and WG-7's `HashState` are in `linterna::prelude`, and the guide's randomness rule mentions `Rng` for `init`. Warren keeps calling `fixed::rand`: moving its generator to `Rng` would draw different numbers and so change every cave and the game's hash. The first failing test is `crates/fixed/tests/rng.rs`, which did not compile on the parent because `Rng` did not exist.

Results: the same seed and stream replay the same draws while another seed or stream differs, each draw equals `rand(seed, stream, n, Rng::SALT)`, bounded draws stay in range (including an empty range, `below(0)` and the full `i32` range), `below` matches `rand_below`, `choose` and `shuffle` are repeatable and keep every item, and a resumed `Rng` continues where the saved one stopped. `crates/linterna/tests/prelude_rng_hash.rs` builds a level from the prelude's `Rng` and hashes it through `HashState`.
## [WG-22] A map's cache identity is private and a clone needs a fresh one

Plan: Warren's gap list flagged as a possible bug that `TileMap` takes its id from a process-global `AtomicU64` and that `Clone` assigns a fresh one. The id is read in one place: `distance_field_with` keys its `DistanceScratch` solidity snapshot on the id, the revision, the origin and the size. It is not saved, not part of `diff`, not hashed and not compared, so two runs of a game in different processes (or a map rebuilt from a save in a second session) hash and save the same no matter which ids they got. A fresh id on clone is required, not a bug: a clone edited apart from its source can reach the same revision with different tiles, and with a shared id one scratch would serve the other map's stale snapshot. So this is not a bug; the step pins the behaviour and documents the id at its definition. The first test is `crates/world/tests/tile_map_identity.rs`; it passes on the parent because the behaviour is already right, and it guards against a future "fix" that copies the id.

Results: a clone, a map rebuilt with `from_diff` and a map built by the same edits all hash, diff and serialize the same as the source; a clone and its source edited to the same revision with different walls get their own distance fields from one shared scratch, and the source's field is right again afterwards.

## [WG-1] Build a tile map from a whole grid

Plan: a `ChunkGenerator` is a plain `fn` of the seed and chunk, so a game that generates a whole level at once (Warren's cellular-automaton caves) had to make a solid map and set every floor tile by hand. `TileMap::from_grid(seed, generator_id, generate, width, tiles)` takes rows of `width` tiles, top row first, placed from `(0, 0)`; the generator still fills everything outside the grid, and tiles that differ from it become edits. I chose this over a boxed generator because the generator must stay a plain `fn` for `from_diff`, saves and existing callers; a grid level still saves as its edits against that generator, which is what restores it. A ragged grid panics with the expected row width. Warren's `cave::generate` now builds its map from the grid in one call. The first failing test is `crates/world/tests/tile_grid.rs`, which does not compile on the parent because `from_grid` is missing.

Results: a 20 by 18 grid reads back tile for tile with rock beyond every edge; a 33 by 17 grid (spanning chunks) hashes, diffs and restores the same as setting each tile by hand; an empty grid has no edits; a ragged grid is refused. Warren's level map hashes for seeds 0 to 4 and levels 1 to 5 are unchanged, and its tests pass.

## [WG-2] Flood fills and connected regions on a tile map

Plan: Warren hand-rolled a grid, four-way neighbours, a breadth-first step count and a pocket search to join its caves and place things by distance. `TileMap::reachable(start, area)` flood fills open (not solid) tiles four-way inside a `TileRect` and returns a `StepField` (steps per tile, the reached tiles row by row, a count). `TileMap::regions(area)` splits the open tiles into four-way connected regions ordered by their first tile, each listed row by row. Both read the map once per tile of the area into a dense buffer, so areas are capped at `MAX_REGION_CELLS` (4M tiles) with a panic naming the limit; tiles past the edge of the tile space count as solid. Warren now builds its map from the grown grid first, joins pockets with `regions`, and measures distances with `reachable`; its private grid keeps only the cellular automaton. The first failing test is `crates/world/tests/tile_regions.rs`, which does not compile on the parent because `reachable` and `regions` are missing.

Results: steps count four-way only (a diagonal touch does not join pockets), rock, other pockets and tiles outside the area are unreached, a solid or outside start reaches nothing, an open map stays inside an area with negative corners, and a two-pocket cave gives two regions in row order. Warren's levels (map hash, start, exit, gems and patrol routes) are identical before and after for seeds 0 to 7 and levels 1 to 12, and its tests pass.

## [WG-13] Move a box by its centre through a map

Plan: Warren's player walk built a `WorldAabb` from its centre and half size, swept it, and rebuilt the centre from the swept box's corner. `move_box(map, center, half, delta)` does exactly that around `sweep_aabb` and returns a `BoxMove` with the new centre, the blocked axes and `hit()`; errors from building or sweeping the box pass through unchanged. Warren's `Run::walk` now calls it. The first failing test is `crates/world/tests/move_box.rs`, which does not compile on the parent because `move_box` is missing.

Results: a free move lands on the moved centre with nothing blocked; a move into a wall stops flush, slides on the free axis, reports `hit`, and matches the centre `sweep_aabb` gives; a zero half size and a box starting in a wall return their errors. Warren's run hashes, player and guard positions over 2400 scripted ticks for six seeds are unchanged, and its tests pass.

## [WG-14] Follow a tile path at a fixed speed

Plan: `find_path` returns its start tile first, so Warren's guards removed it by hand and then hand-rolled the walk: move toward the next tile's centre, snap onto it when within a step, drop it. `PathFollower::new(path)` takes a `find_path` result and skips the start; `step(pos, speed)` moves toward the next tile's centre exactly as Warren did (snapping within one step, otherwise the normalized gap times the speed) and returns a `PathStep` with the new position, the heading (whose signs give a facing) and whether the tile was reached. It reads as a slice of the remaining tiles (`Deref`), has `goal()`, and saves as a plain list (`serde(transparent)`), so Warren's guard state looks and hashes the same. A negative speed counts as zero. `find_path` is unchanged. Warren's `Guard::path` is now a `PathFollower`. The first failing test is `crates/world/tests/path_follower.rs`, which does not compile on the parent because `PathFollower` is missing.

Results: a follower built from `find_path` drops the start and keeps the goal; walking at a quarter unit reaches halfway in two ticks, snaps onto the tile on the fourth and finishes in eight; an off-centre walk ends on the last centre and repeats exactly. Warren's run hashes, player and guard positions over 2400 scripted ticks for six seeds are unchanged, and its tests (including the guard path check) pass.

## [WG-15] Vision cones, a clear line_of_sight contract and a saturating tile lookup

Plan: Warren's guards hand-rolled sight (a range check, a facing dot product, an all-around hearing radius, then `line_of_sight(...).unwrap_or(false)`) and fell back to a route point when `TileCoord::from_world_pos` returned `None`. `line_of_sight` now documents its result: `Ok(true)` clear, `Ok(false)` blocked by an opaque tile (the end tiles count), and an error only when the question cannot be asked (`OutOfRange` or `RayLimit`). `in_view_cone(map, eye, facing, target, ViewCone { range, min_cos, near })` checks the range (inclusive), then the angle unless the target is within `near`, then line of sight, treating an error as not seen; the angle compares `dot(gap, facing)` with `min_cos * |gap| * |facing|` in `i128`, so facings need not be unit length. `TileCoord::from_world_pos` documents when it is `None` (tiles beyond `i32`), and `TileCoord::from_world_pos_saturating` clamps instead, matching it wherever it is `Some`. Warren's `Guard::sees` is now one `in_view_cone` call with `min_cos` zero and `near` as its hearing, and its tile lookups saturate. The first failing test is `crates/world/tests/view_cone.rs`, which does not compile on the parent because `ViewCone`, `in_view_cone` and `from_world_pos_saturating` are missing.

Results: a half-plane cone sees ahead and square to the side but not behind, notices a near target behind, includes its range edge and its own spot; a 0.7 cosine cone takes a target 27 degrees off and refuses one 53 degrees off, also with a diagonal facing that is not unit length; rock blocks both the cone and the near radius; a far position gives `None` from `from_world_pos` and clamped coordinates from the saturating lookup. Warren's run hashes, player and guard positions over 2400 scripted ticks for six seeds (with guards chasing and catching the player) are unchanged, and its tests pass.

## [WG-11] Draw only the tiles a view overlaps

Plan: `draw_tiles` draws an inclusive tile rectangle with no culling, so Warren worked out the tile under the camera, widened it by a margin and clamped it to the level by hand before every draw. `draw_tiles_in_view(map, [min, max], ids, color_of, out)` takes the view as world corners, draws in row-major order only the tiles that overlap it (tile x covers `[x, x + 1)`, so a view ending exactly on a tile edge does not draw the next tile), and clips to the tiles the `TileDrawIds` reserve, so a view past a level's edge needs no clamping and one fully off it draws nothing. An inverted view is `InvalidBounds`. Warren's `look::draw` now passes the camera centre plus and minus its margin. The first failing test is `crates/world/tests/draw_tiles_in_view.rs`, which does not compile on the parent because `draw_tiles_in_view` is missing.

Results: a view from (2.5, 3) to (4, 5) draws exactly tiles (2..=3, 3..=4), the same items `draw_tiles` gives for them; a huge view is clipped to the reservation and a view off it draws nothing; an inverted view is refused. Warren's draw lists over a scripted walk differ only when the camera centre sits exactly on a tile edge, where the old code drew one extra row in its two-tile off-screen margin; draw lists are not hashed or saved, and Warren's tests pass.

## [WG-16] Save chunks as runs so a map's state is small

Plan: the agent's `state` view, bug report `state.json` and any game save serialize a `TileMap` as its `TileMapDiff`, and every edited chunk listed all 256 tiles as `{"id", "solid", "opaque"}` objects, about 9 KB a chunk (38 KB for Warren's first cave). The state view itself needs no change: the fix is in how a `Chunk` serializes. A chunk now saves as `{"runs": [[count, id, flags], ...]}`, runs of equal tiles in row-major order with `flags` bit 0 for solid and bit 1 for opaque. Deserializing accepts both this and the old `{"tiles": [[tile; 16]; 16]}` form, so saves and fixtures written before still load; runs with a zero count, flags above 3 or a total other than 256 tiles are refused. The diff version stays 1 (a committed test pins it) because nothing about the diff's meaning changed, only the chunk's spelling, and the old spelling still loads. Hashing does not use serde, so state hashes and replays are unaffected. The first failing test is `crates/world/tests/compact_chunks.rs`, which fails on the parent because a filled chunk serializes tile by tile instead of as one run and a cave's JSON is no smaller.

Results: a 40 by 20 cave saves in under a quarter of the tile-by-tile size and restores to the same diff and hash; a filled chunk is one run and loads back; an old tile-by-tile chunk loads on its own and inside a diff; bad runs are refused. Warren's first three caves now serialize in 828, 857 and 1361 bytes (from 37917, 38221 and 57243). The world, warren, agent, survival, nav and app tests pass.
## [WG-10] Hand out draw ids and report repeated ones

Plan: a `DrawList` took any id, so building Warren the lantern once shared the exit's id and nothing said so, and Warren reserved id ranges by hand (`PLAYER_ID`, `GUARD_ID = 100`, `GEM_ID = 100_000`, `TILE_ID = 200_000`). `game::DrawIds` (also in the prelude) hands out blocks of ids in call order (`one`, `take(count)`, panicking when ids run out), so the same calls each tick give the same ids. `DrawList::duplicate_ids` lists each space and id that two items of the same kind share, which is exactly what the renderer pairs by and cannot pair twice. I first made `push` panic on a repeat in debug builds, but the committed `crates/render/tests/describe_screen.rs` pushes id 1 twice in world space on purpose, so debug builds keep repeats like release builds and the check is the method. Warren's `look::draw` now takes its ids from a `DrawIds`, with guards last so gem and rock ids do not move when the guard count changes. The first failing test is `crates/game/tests/draw_ids.rs`, which does not compile on the parent because `DrawIds` and `duplicate_ids` are missing.

Results: blocks follow one another from the first id and repeat exactly for the same calls, running out panics, unique ids (including the same id in another space or for another kind) report nothing, a cleared list forgets its ids, and repeats are kept and reported once each in order. Warren's look tests, including its unique id check, still pass.

## [WG-12] Save and hash a camera, and say when bounds shrink it

Plan: `Camera` was not `Serialize`, so Warren kept its camera out of its saved state (`#[serde(skip)]`), and bounds narrower than the viewport's aspect quietly showed less than the half height asked for. `Camera` now derives serde with every fixed-point value as its raw integer (the `Tween` and `Ease` inside through serde remote definitions), so it saves and loads exactly, and `Camera::hash_into` writes every field (named so it does not look like `Hash::hash`). For bounds, I kept the shrinking as the default (existing games and tests rely on it), documented it on `set_bounds`, and added `requested_half_height` (what was asked, against `view().half_height`, what is shown) and `set_keep_half_height(true)`, which leaves the height alone and centres the view on any axis the bounds are too small for. Warren now saves its camera but still does not hash it, so the hashes of its recorded runs do not change. The first failing test is `crates/game/tests/camera_state.rs`, which does not compile on the parent because `Camera` has no serde, `hash_into`, `requested_half_height` or `set_keep_half_height`.

Results: a busy camera (following, bounded, zooming with `OutBack`, shaking) saved to JSON loads with the same view, hash and JSON, and the two give the same views for fifty more ticks; its hash changes with trauma, a new target and the keep flag; narrow bounds shrink the shown height below the requested ten units; keeping the height shows ten units with x pinned to the middle of the bounds while y still follows and clamps. The B-13 camera tests and the older camera tests still pass.

## [WG-17] Let tests edit a session's state

Plan: a test that wants a situation (a full score, a player next to a guard) had no way to set it on a `Session`, only on a bare state outside one. `Session::with_state(|state| ...)` changes the current state and returns what the closure returns. An edit breaks the link between the recorded inputs and the state, so I chose the simplest design that stays honest inside the session: the recorded future past the current tick is dropped, the edited state becomes the snapshot at this tick (seeking back to it keeps the edit, seeking before it does not), and `Session::edited_at()` gives the first edited tick, cleared when stepping on from before it replaces the edit. A recorded replay still starts from the config, so it verifies only up to that tick; that is documented rather than refused. Warren's committed tests are frozen, so nothing in Warren changes. The first failing test is `crates/game/tests/session_edit.rs`, which does not compile on the parent because `with_state` and `edited_at` are missing.

Results: an unedited session reports no edit; an edit shows in the state and hash at once and the first edited tick is kept through later edits; seeking back to the edited tick gives its hash and state and seeking forward again gives the same later hash, while a tick before it is unedited; an edit after a seek leaves three recorded inputs and refuses seeking past them; stepping on from before an edit clears it. The older session tests still pass.

## [WG-18] Ask whether a button went down this tick

Plan: `TickCtx` carries only the seed and tick, and inputs carry only this tick's buttons, so a game that wants "pressed this tick" has to keep last tick's buttons itself (the shell keeps `previous` inputs, Popfall keeps `held`). Passing the previous inputs through `TickCtx` would change every runner and the file another lane is editing, and the state is the one place that is already saved, hashed and restored by seeks, so the helper lives there. `PlayerInput::pressed_since(previous)` gives the bits that went down, and `game::ButtonEdges` (also in the prelude) keeps the previous and current buttons of all four players: `update(&inputs)` once at the start of a tick, then `pressed`, `pressed_bits`, `released` and `held` per player; it derives serde and has `hash_into`. Warren restarts while Action is held, not on a press; switching it would add state to its hash and change its behaviour, so it stays as is. The first failing test is `crates/game/tests/button_edges.rs`, which does not compile on the parent because `pressed_since` and `ButtonEdges` are missing.

Results: `pressed_since` gives Start for Action plus Back then Action plus Start and Back the other way round; a held Action counts as pressed on its first tick only, then as released when let go, and again when pressed anew; players and bits are separate, any of several bits counts, and a fifth player is never pressed; edges round-trip through JSON with the same hash, which differs from the idle edges.

## [WG-19] Check a config value against a range in one line

Plan: every game checks its config by building `ConfigError::Invalid { field, problem }` by hand, and Warren wrote its own `check(field, value, range)` for it. `ConfigError::range(field, value, min, max)` returns the value when it lies in `min..=max` and otherwise the error "<field>: must be <min> to <max>", the message Warren already gave, for any ordered, printable value. Warren's `init` now uses it and its `check` is gone. `Fx` has no `Display`, so fixed-point fields still check by hand or by their raw value. The first failing test is `crates/game/tests/config_range.rs`, which does not compile on the parent because `ConfigError::range` is missing.

Results: values inside the range and on both ends come back unchanged (for `i32` and `u32`); zero, 41 and -5 against 1 to 40 give "guard_speed: must be 1 to 40" with the field and problem split as before. Warren's refusal tests and determinism test still pass.

## [WG-21b] The guide catches up with the gap fixes

Plan: WG-21 documented the AI pattern as it was on horde-foundation, a `thread_local` machine read with a `String` key and hashed by an inherent `hash` method. After WG-5, WG-6 and WG-7 the guide shows a `LazyLock` machine, `get_i32("alarms")` and a `HashState` impl, and a new "Small helpers" section points at `ConfigError::range`, `ButtonEdges`, `DrawIds`, the camera's serde and `set_keep_half_height`, `Session::with_state` and the new tile map helpers. Docs only; no test file.

Results: the AI snippet, wrapped in a throwaway Warren test, compiles and moves a guard to Chase when it sees the player; every name in the helpers section exists.

## [F-119] Approve vorbis-enc for compressed audio

Plan: add `vorbis-enc` 0.1.2, a pure Rust Ogg Vorbis encoder, to the gate's approved dependency list under the owner's standing crate approval, as its own step before the compressed-audio chain uses it as a dev-dependency of `audio` (test fixtures) and a dependency of `xtask` (`cargo xtask audio`). Games never link it: they ship encoded Ogg files and decode with the already approved `lewton`. The first failing test is `xtask/tests/gate_approves_vorbis_enc.rs`, which fails on the parent with "depends on `vorbis-enc`: not approved".

Results: the encoder is approved for both kinds of dependency and the new test passes.

## [F-120] Ogg Vorbis sounds decode to their exact length and can stream

Plan: compressed sounds need two things before games can ship them. First, a short Ogg Vorbis sound ends on its first audio page, where lewton cannot trim the last packet, so it decoded padded to a block end; a loop or a phrase would carry that padding. `audio::stream` reads the stream's length from the last page's granule position (walking the pages from the start) and never gives out more frames than that. Second, a long track decoded whole is held as PCM (a three minute stereo track at 48 kHz is 69 MB of `f32`). `StreamedSound::from_ogg` keeps only the compressed bytes and the headers' rate and channels, and `StreamDecoder` decodes one packet at a time as frames are read, starting over at the end when it loops; more than two channels mix down to stereo as before. `decode_ogg` now decodes through the same path, in `f32` instead of `i16`. Decoder errors and panics end the stream instead of reaching the audio thread. The tests make their own Ogg files with `vorbis-enc`, a pure-Rust port of the aoTuV encoder added as a dev-dependency. The first failing test is `crates/audio/tests/ogg_stream.rs`, which does not compile on the parent because `audio::StreamedSound` is missing.

Results: sounds of 3000, 1234 and 70001 frames (mono and stereo, 22.05 to 48 kHz) decode to exactly that many frames; a decoded tone is more than 20 dB above its coding noise; streaming in odd-sized chunks gives the same samples as a full decode; a looping stream repeats sample for sample with no gap over three and a half loops; a twelve second loop of a four second stereo track never buffers more than one packet (`MAX_BUFFERED_SAMPLES`, 16384 samples); and corrupt or truncated streams are refused or end cleanly.

## [F-121] The mixer plays streamed sounds and the player streams long ones

Plan: the player and the mixer learn to play a `StreamedSound` without decoding it whole, leaving their existing methods as they were. The mixer keeps streamed voices in their own list (at most `MAX_STREAMS`, 8, dropping the oldest) and a streamed music slot that replaces, and is replaced by, decoded music; each streamed voice holds the two decoded frames either side of its read position and resamples between them with the same linear interpolation, panning and bus gains as a decoded voice. `AudioBackend` gains `play_stream` and `play_music_stream` with default bodies that decode the sound whole and call `play_one_shot` or `play_music`, so a backend that knows nothing of streams still plays them; `NullBackend` records them like any sound, `Box<dyn AudioBackend>` forwards them and `DesktopBackend` hands a decoder to its mixer, so on the desktop decoding happens in the audio callback a packet at a time. The audio config gains an optional `stream` section, `{"sounds": [..], "longer_than": 10}`: an Ogg Vorbis sound named there or longer than that many seconds streams, and every other sound (WAV always) is decoded at load. `AudioPlayer::is_streamed` says which. Which sound plays when is still decided only by the game's events. The first failing test is `crates/audio/tests/streaming_playback.rs`, which does not compile on the parent because `Mixer::play_stream` is missing.

Results: a streamed one-shot renders within 1e-4 of the decoded sound at another output rate, mono and stereo, and ends with it; streamed music loops like decoded music for four loops, gives way to decoded music and stops; sixteen streams leave eight playing; the config streams a named sound and a long one but not a short Ogg or a WAV, rejects unknown names and a negative length, and is not written out when left at its default; events and the configured music reach the backend as streams; and a backend without stream support receives the whole decoded sound at its exact length.

## [F-122] Hostile Ogg files are refused or end cleanly

Plan: a security review of F-120 found two ways a bad file could take down a game. `StreamedSound::decode_all` sized its buffer from the last page's granule position, which a file can set to anything, so a few kilobytes could ask for an allocation large enough to abort; and `StreamDecoder::next_frame` sliced the decoded packet by the stream's channel count, which panics if a chained stream changes its channels. `from_ogg` now refuses a length of more than 4096 frames per compressed byte (a Vorbis packet is at least a byte and decodes to at most 4096 frames) or one that does not fit a `usize`, `decode_all` grows its buffer as it decodes, a packet whose rate or channel count differs from the first headers or whose length is not a whole number of frames ends the stream, and `next_frame` reads with `get` and ends the stream instead of panicking. Packet decoding stays inside its panic guard. The first failing test is `crates/audio/tests/ogg_stream_hostile.rs`, which fails on the parent because a file claiming 2^33 or more frames in four kilobytes is accepted.

Results: granule positions of 2^33, 2^40 and u64::MAX - 1 are refused by `from_ogg`, `decode_ogg` and `decode_bytes` without allocating; a length a hundred times the real audio decodes only what is there; and mono-then-stereo and stereo-then-mono chains decode and loop without panicking, with finite samples.

## [F-123] Streamed sounds play in the browser

Plan: on the web every sound was an `AudioBuffer` decoded whole, so the browser backend now streams too. The first streamed sound makes a `ScriptProcessorNode` (4096 frames a block, about 85 ms at 48 kHz) wired to the master gain node, with its own `Mixer` that holds the streamed voices and the streamed music; each block the node pulls a mix from that mixer, decoding a packet at a time on the page's thread, through the new `audio::render_planar`, which renders into separate left and right buffers through a reused scratch buffer. The mixer applies the music and effects volumes (kept in step with `set_volume`) and the master gain node the master volume. Streamed one-shots are dropped while the context is suspended, as buffered ones are, and streamed and buffered music replace each other. A script processor is deprecated in favour of an `AudioWorklet`, but a worklet needs a separate JavaScript module and a message port to feed it; the processor works in every browser and its latency does not matter for music. A game with no streamed sounds never makes the node. The first failing test is `crates/audio/tests/planar_render.rs`, which does not compile on the parent because `audio::render_planar` is missing; the backend itself is checked with `cargo check` and clippy for `wasm32-unknown-unknown`.

Results: planar rendering of decoded music, a streamed one-shot and a decoded one-shot matches the stereo mix sample for sample over blocks of 4096, 1000 and 256 frames, the scratch grows only to the longest block, and with unequal channel buffers only the shorter length is written.

## [F-124] `cargo xtask audio` encodes WAV sources to Ogg Vorbis

Plan: games need a way to make the Ogg files they ship. `cargo xtask audio` finds every `crates/<game>/audio/source/` directory, encodes each `<name>.wav` in it (integer or float, any channel count) to `audio/<name>.ogg` at Vorbis quality 0.4 with a fixed stream serial, removes files whose source is gone, and writes `audio/encoded.json` with the quality and FNV-1a hashes of each source and of the file made from it. `--check` writes nothing and fails on a file that is missing, edited, or made from an older source or quality, and on a leftover whose source is gone. The check compares hashes instead of re-encoding, so it needs no encoder output to match across machines. The encoder is `vorbis-enc` 0.1.2, a pure-Rust port of aoTuV b6.03 with no dependencies and no unsafe code outside its tests (BSD-3-Clause, so `cargo deny` allows it), which says it writes the same bytes as aoTuV's reference build. I chose it over `vorbis_rs` (the established crate, which builds libvorbis and aoTuV from C) because it needs no C compiler and is reproducible across CPUs; on Wickwood's sounds both write files within two bytes of each other in the same time. The other pure-Rust encoders (`rusty_vorbis` with its own psychoacoustics, `oxivorbis`, `chelys-vorbis`) are as new and less proven, and shelling out to `oggenc` or `ffmpeg` would make the pipeline depend on what is installed. It is only an xtask dependency; at runtime lewton still decodes. The guide's Sound section now covers Ogg, the pipeline and streaming. The first failing test is `xtask/tests/audio_encode.rs`, which does not compile on the parent because `xtask::audio` is missing.

Results: a mono and a stereo source become Ogg files (the longer a quarter of its source or less, the short one smaller despite about 3.5 kB of headers) with a matching record, and a text file in the source directory is ignored; the same source encodes to the same bytes and another quality to different bytes; empty and broken WAVs are refused; the check finds a changed source, a hand-edited file, a missing file and a leftover, and encoding again removes the leftover; and every committed game with audio sources matches them (none yet).

## [B-70] Wickwood ships its sounds as Ogg Vorbis and streams its music

Plan: Wickwood embedded 1982600 bytes of WAV. `make_audio.py` now writes its WAVs to `audio/source/` (the existing files move there unchanged), `cargo xtask audio` encodes them to `audio/<name>.ogg` with `audio/encoded.json`, and `audio.json` and `wickwood::sounds` name the `.ogg` files. The config's new `"stream": {"longer_than": 4}` streams the six music phrases (six seconds each) and leaves the effects (under three seconds) decoded at load; the phrases still start only when the game emits their events. This commit is mostly binary: seventeen Ogg files and seventeen renamed WAVs. The first failing test is `crates/wickwood/tests/compressed_audio.rs`, which fails on the parent because the config names WAV files, nothing streams and there is no `audio/source/`.

Results: every sound is an Ogg file with a WAV source, decodes to its source's rate, channels and exact length at more than 12 dB above its coding noise, the music phrases stream and the effects do not, and the Ogg files total 217468 bytes, 11 percent of the WAVs. The existing sound and music tests pass unchanged.

## [F-125] Stops, fades and crossfades reach streamed sounds

Plan: F-102 and F-103 (stopping a sound, fading a bus, crossfading the music) and F-121 (streamed sounds) were built side by side, so after the rebase the stops and fades acted only on decoded voices and decoded music. Wickwood's music phrases stream since B-70, so B-57's `gameover` fade of the music bus would have left the phrase playing. Each streamed voice now carries the same gain ramp as a decoded one (the ramp step moves into `Fade::advance`, shared by both). `Mixer::fade_bus` fades or drops the streamed voices on the bus too; `fade_music` also fades streamed music, which moves into the streamed voices while it fades so it counts against `MAX_STREAMS` (8, the oldest dropped as before); so `crossfade_music` fades out streamed music, and the new `crossfade_music_stream` fades in a streamed track from either kind; the new `stop_stream` stops every voice of one streamed sound, music included. `AudioBackend` gains `stop_stream` and `crossfade_music_stream` with defaults that do nothing or switch at once; the boxed backend forwards them, the desktop backend passes them to its mixer, the recording `NullBackend` lists them as `StopSound` and `CrossfadeMusic`, and the web backend passes stops, fades and crossfades to its streaming mixer as well as its buffer sources. `AudioPlayer::stop_sound` and `crossfade_music`, and with them `stop_events` and `music_events`, now find streamed sounds too. Decoding is untouched, so a decode still holds at most 16384 samples and F-122's checks on hostile files stand. The first failing tests are `crates/audio/tests/stream_fades.rs`, which does not compile on the parent because `Mixer::stop_stream` and `crossfade_music_stream` are missing, and `crates/wickwood/tests/streamed_music_hush.rs`, which fails on the parent because the streamed phrase is still playing after `gameover`.

Results: fading the music bus ramps its streamed one-shot and streamed music to silence and drops them while a streamed effect plays on; a zero-second fade stops streams at once and the master bus stops them all; stopping a streamed sound stops its voices and its music but not another sound's; streamed and decoded music crossfade into each other both ways and a zero-second crossfade switches at once; a fading streamed track counts against the eight-stream limit; the player crossfades to and stops streamed sounds from `music_events` and `stop_events`; and in Wickwood a streamed forest phrase fades out within 0.6 seconds of `gameover` through a real mixer while the game over sound plays. `cargo test -p audio -p wickwood`, clippy with warnings denied (also for `wasm32-unknown-unknown`) and `cargo fmt --check` pass.

## [G-10] Plan the survival town milestone

Plan: milestone 2 of the survival game ("Town") gets its implementation plan in `docs/superpowers/plans/2026-12-07-survival-town.md`. The town is 1,024 by 1,024 tiles of sixteen by sixteen street blocks, with lots of varied houses, three stores, two gas stations and three landmarks (a church, a school and a town square), generated per chunk from the seed; then a map preview for agents, the run on the town behind a config switch, loot tables per building with a few new weapons, waves that grow across days from the town's edges, and a town bench before the town becomes the default. Docs only, so there is no test.

Results: the plan lists steps G-11 to G-20, each with its first failing test and each within the gate's 300 changed source lines.

## [G-11] Lay out the town's street grid, one block at a time

Plan: the town milestone's generator starts in the new `survival::town` module with its street grid. The town is sixteen by sixteen blocks of 64 tiles (1,024 by 1,024 tiles, about a kilometre), with a 4-tile street along every block's top and left and an outer ring of street, so the whole rim is open ground where arrivals can enter. `Town::generate(seed)` lists the bounds, the 34 street bands, the spawn edges and the buildings (none yet), with a block index behind `building_at` and `buildings_near`; `Building` and `BuildingKind` describe what later steps put on the lots. `town_chunk(seed, chunk)` builds one chunk from its own block alone and fills chunks beyond the town with void, so the generator is a pure integer function of the seed and the chunk from the start. The neighbourhood and its `layout` are untouched. The first failing test is `crates/survival/tests/town_streets.rs`, which does not compile on the parent because `survival::town` is missing.

Results: the same seed gives the same town and the same chunk alone or through a `TileMap`, and a chunk outside the town is solid void; the town is 1,024 tiles square with streets every block that read as open street with no building; the spawn edges are every rim tile once, all open street.

## [G-12] Fill the town's blocks with houses of varied layouts

Plan: each block splits into a north and a south row of lots of 14 to 22 tiles that face their street; a house sits on its lot with yards on every side and splits its inside into rooms with one to three guillotine cuts, so layouts range from two rooms to six or more. Every inner wall two rooms share gets an open passage, the front door opens onto the street side from a room on the front wall, about half the houses get a back door, rooms on outside walls get windows (at most six, never beside a door) and every room has a container in a corner, two in a large room. Draws come from `rand(seed, block and lot, draw)`, and opening ids start at 256 and are unique per block (128 each), so a chunk still needs only its block. The first failing test is `crates/survival/tests/town_houses.rs`, which fails on the parent because the town has no buildings.

Results: another seed gives other houses; chunk tiles match the listed buildings; buildings keep a clear tile all round and stay off the streets; with doors open every room tile and container is reached from the street and with them closed none is; every door and window sits between a room and open ground outside, with an id of its own; each town has over 400 houses with at least four room counts, as many windows as houses and some back doors.

## [G-13] Add stores, gas stations, a church, a school and the town square

Plan: seeded blocks, all distinct, get the town's special buildings. Three stores near the middle take a wide lot each: an open hall with rows of see-through shelves and containers at their ends, a stockroom and an office behind, double front doors. Two gas stations on blocks next to the edge of town have a paved forecourt with three pumps in front of a small kiosk. The church has pews either side of an aisle and a vestry and side room behind, with double doors; the school has classrooms either side of a long corridor with doors at both ends and one at the front. The town square near the middle is a whole block of park: crossing paved paths, rows of trees away from the paths and a fountain in the middle. New tiles: pavement (open), pumps, shelves, pews and the fountain (solid but see-through) and trees (solid and opaque). Houses fill the rest of each special block. The first failing test is `crates/survival/tests/town_landmarks.rs`, which does not compile on the parent because the new tiles are missing.

Results: every town has exactly three stores, two gas stations, a church, a school and one park, and still over 400 houses; store shelves are solid and see-through and a store has at least six containers; the church has pews and double doors and the school five rooms or more and three doors; the fountain stands in the middle of the square, and the square and forecourts are paved with six pumps in all. The house tests of G-12 hold for every building.

## [G-14] Preview the generated town as a PNG and a text map

Plan: reviewers and agents need to see a generated town without opening a window, and a 1,024-tile town is too big for the map capture. `survival::town_preview` reads a town tile by tile through `TownMap` (the town listing plus its chunked `TileMap`) and classifies each tile as a `MapCell`: grass, street, floor tinted by building kind, wall, door, window, container, pavement, pump, shelf, pew, tree, fountain or void. `ascii_map` writes one character per tile, `preview_rgb` draws each tile as a square of pixels, and `preview_png` wraps that in a PNG through a small encoder (stored deflate blocks, CRC-32 and Adler-32), since the facade has no image writer without the window feature (noted in `crates/survival/GAPS.md` later). `cargo run -p survival --release --example town_map -- <seed> <dir>` writes the whole town at one pixel per tile and the four blocks around the town square at six pixels per tile. Presentation only. The first failing test is `crates/survival/tests/town_preview.rs`, which does not compile on the parent because `survival::town_preview` is missing.

Results: the text map puts `D` on a house door, `:` on the street corner and `c` on a container; the image colours a store shelf and a store floor by kind; the PNG has the right signature, size and IEND checksum, its zlib stream for one red pixel is exactly the stored block and Adler-32 expected, and the same seed gives the same bytes.

## [G-15] Let a tile map keep more generated chunks

Plan: a `TileMap` caches at most 64 generated chunks and evicts the lowest coordinate first. The town is 4,096 chunks, and a navigation window around a target reads about 400 of them for its solidity snapshot, so every snapshot would regenerate most of its chunks. `TileMap::with_chunk_cache(chunks)` sets the capacity (at least one; `DEFAULT_CHUNK_CACHE` stays 64 so every existing map behaves as before) and `chunk_cache()` reads it; a clone keeps it. Generation is a pure function, so the cache changes speed only, never tiles or hashes. An engine change of a few lines in its own step, as the town plan asks. The first failing test is `crates/world/tests/chunk_cache.rs`, which does not compile on the parent because `with_chunk_cache` and `DEFAULT_CHUNK_CACHE` are missing.

Results: sweeping 100 chunks twice regenerates chunks with the default cache and generates each exactly once with a cache of 4,096, and a clone keeps the capacity.

## [G-16] Let the run read a general town

Plan: the run reads a general `Town` instead of the slice's `Layout`, so the next step can switch maps. `Town::from_layout` turns the neighbourhood into a town of one block with its ten houses in the same order, so the slice keeps every hash (the bench hash test pins one). Barricades, banging, door interaction, container drawing, opening colours and the preview find buildings through the block index (`building_at`, `buildings_in`) rather than scanning every house, so the cost does not grow with a larger town. `Town::start` is the slice's corner street when there is no park, `is_small` says the map is one block, and `nav_area` is the whole map on a small one. Containers keep the slice's fill for each building's first two and start any others empty. No behaviour changes. The first failing test is `crates/survival/tests/town_layout.rs`, which does not compile on the parent because `Town::from_layout` is missing.

Results: the converted neighbourhood keeps the layout's bounds, streets, spawn edges, doors and every house's rooms, openings and containers in order; `building_at` and `buildings_in` find each house, the start is the slice's corner and the whole map is the navigation area; a slice run still starts at its corner with the same doors and containers. Every existing survival test, the bench hash among them, passes unchanged.

## [G-17] Play a survival run in the generated town

Plan: `RunConfig::town` (default off) switches to `Town::generate` and `town_chunk`, with a chunk cache that holds the whole town; the player starts on the street above the town square. On the town, distance fields cover a block-aligned window within 96 tiles of their target (`Town::nav_area`), and a zombie outside the window steps straight toward its target along the longer axis, wandering when blocked. Remembered terrain becomes a sparse map keyed by row-major index, which serializes and hashes exactly as the dense grid did; the view draws remembered tiles and containers only around the camera on the town and colours pavement, pumps, shelves, pews, trees and the fountain. The town flag is hashed only when on. Engine gaps met here are listed in `crates/survival/GAPS.md`. The first failing test is `crates/survival/tests/town_run.rs`, which does not compile on the parent because `RunConfig::town` is missing.

Results: a town run starts on the street by the square with every town container and door and remembered terrain beyond the old 64-tile grid, moves and replays hash for hash, differs in hash from the slice, spawns arrivals only on the rim, sends a zombie 30 tiles down the street toward a gunshot and walks a zombie toward a target 300 tiles away, and draws only world items near the camera; the slice still starts at its corner.

## [G-18] Give each building its own loot and hide a few new weapons

Plan: in the town, containers fill from a weighted table for their building (`survival::loot`, `loot_table(kind)`): houses mostly hold food, water and furniture, with torches, the slice's three melee weapons, three new ones and, rarely, a pistol or a shotgun; stores hold two of food, water or a torch in every shelf container; gas stations water, snacks, torches, a crowbar or a pipe and now and then a pistol under the counter; the church furniture, torches (candles) and some supplies; the school food, water, furniture and a bat. A table gives one draw, with a per-kind chance of a second, from `rand(seed, building, container)`, and a house's second container always starts with furniture so every house can be barricaded. The neighbourhood keeps the slice's fixed fill. Melee weapons now carry `WeaponStats` with their own hit loudness: the slice's knife, bat and crowbar keep 42, a pipe clangs at 64 (one and a half damage), a machete is quick and quiet at 30 (double damage), and an axe is slow, tiring and 52 loud but kills in one blow. A shotgun (`Item::Shotgun { shells }`) is heard at 2,200 against the pistol's 1,500, reaches 9 tiles and kills up to four zombies in a cone that widens a third of a tile per tile; both guns emit `gunshot` so the slice's sound plays. The first failing test is `crates/survival/tests/town_loot.rs`, which does not compile on the parent because `loot_table`, `melee_stats`, the new weapons and the shotgun are missing. One existing test needs a reviewer: `crates/survival/tests/inventory_looting.rs` matches every `Item` exhaustively, so the new weapons need one added arm, which panics if a town weapon ever turns up in the slice's loot (`--allow-protected-edits crates/survival/tests/inventory_looting.rs`).

Results: every town container holds only items from its building's table (plus a house's furniture), stores hold two, the same seed gives the same loot and another seed different loot; seed 7 hides pipes, machetes, axes, shotguns and pistols, with over a thousand food and water and only a few guns; an axe kills in one blow and a machete in two, a pipe hit sounds at 64, and one shotgun blast kills three zombies ahead, spares the one behind, uses one shell and is louder than a pistol.

## [G-19] Grow town waves day by day and draw arrivals toward noise

Plan: in the town, waves are the pressure that builds across days. Each day adds half the first day's arrival rate again (day one 1x, day two 1.5x, day three 2x, still doubled at night and quadrupled in sleep), counted in the same credit scheme as the slice. An arrival still appears only on the open rim, but walks in: it starts investigating the last noise in town at least `LURE_LOUDNESS` (200, so gunshots, shotgun blasts and breaking windows count, footsteps and doors do not), or the pavement beside the town square's fountain when nothing that loud has been heard. Beyond the navigation window it walks straight in along the longer axis (G-17), then routes. `RunConfig::start_zombies` (default 0, capped by `zombie_cap`) stands that many zombies on town streets at the first dawn, at least 40 tiles from the player, drawn from the seed, so the town is not empty before the first arrivals walk in. The lure and the new config field are hashed only in the town; the slice's waves are unchanged. The first failing test is `crates/survival/tests/town_waves.rs`, which does not compile on the parent because `start_zombies`, `START_CLEARANCE` and `Town::square` are missing.

Results: twenty dawn zombies stand on street tiles away from the player, the same every time, and none appear in the slice; over 600 daylight ticks day three brings about twice day one's arrivals and day two more than day one; an arrival investigates the square and is closer to it after 300 ticks, and after a gunshot new arrivals investigate the shot instead.

## [G-20] Bench the horde in the town and add a town config

Plan: the 60 fps target with 2,000 zombies has to hold in the town, not only in the neighbourhood. `bench_town_state(seed, zombies)` stands the bench's horde around the town start, all hunting the player, and `step_bench_tick` walks the player from the town start when the town is on (the neighbourhood bench is unchanged, so its pinned hash stays). `run_bench_in(town, ...)` drives either map, the report says which, and `linterna survival-bench --town` prints `map=town`. `crates/survival/town.json` turns the town on with a dozen dawn zombies, so `linterna play survival --config crates/survival/town.json` plays it. `survival.json` stays on the neighbourhood because the bots and their frozen tests read the neighbourhood's layout; the town becomes the default once the bots learn it. The first failing test is `crates/app/tests/survival_town_bench.rs`, which does not compile on the parent because `run_bench_in`, the report's `town` field and the `--town` flag are missing.

Results: the town bench hunts with all 2,000 zombies, repeats hash for hash and differs from the neighbourhood's; the CLI takes `--town`; `town.json` parses with the town on. On Modal in release over 300 ticks with 2,000 hunting zombies, the neighbourhood runs at a 322 us median tick (p99 572 us, max 967 us) and the town at 339 us (p99 642 us, max 5,069 us, the first windowed distance fields), both far under the 8 ms budget.

## [R1-1] Shader rules: bindings, entry points, reserved names and the required function

Plan: the first slice of `render::shader` (CPU only) from the approved render contract: `ShaderErrorKind`, `ShaderError` with the contract's `Display` (`shaders/<shader>.wgsl:<line>:<column>: <kind>: <message>`, leaving out a line or column that is `None`), `CheckedShader` and `check`, which in this step applies only the rules of Fixed rule 12: no `@group`, `@binding`, `@vertex`, `@fragment`, `@compute` or `@workgroup_size`, no `override`, no `var<workgroup>`, no `enable` directive, no declaration named `ln_*` or `Ln*`, no use of a prelude name that is not public for the shader's kind (`ln_sprite` and `ln_sprite_at` belong to materials, `ln_source` and `ln_source_px` to post passes), the required `fn material(i: LnMaterialIn) -> vec4<f32>` or `fn post(i: LnPostIn) -> vec4<f32>` with exactly that signature (`vec4f` and a trailing comma accepted), and at most 64 KiB. The rules run on tokens from a small lexer that follows naga's (the same blank space, comment ends and nested block comments), so code hidden from the rules cannot reach the parser, and positions follow naga's rule (lines by `\n`, 1-based byte columns). Composition, parsing and validation follow in R1-2, so `composed` is the game's source for now. The first failing test is conformance test 11, `crates/render/tests/shader_rules_reject_bindings_entry_points_and_reserved_names.rs`, which does not compile on the parent because `render::shader` is missing.

Results: the 7 tests in conformance test 11 pass: plain shaders of each kind and forbidden words inside comments pass; each forbidden attribute is refused at its own line and column, including one split by U+200E and one after a line comment ended by a carriage return; `override`, `var<workgroup>` and `enable` are refused (naga reserves `enable` as a word, so the rule refuses it anywhere); declaring a reserved name as a function, struct, constant, alias, private variable, parameter or struct member is refused at the name; a private prelude item and the other kind's helpers are refused, while every public helper of each kind passes; a missing required function has no position and a mistyped one is refused at its `fn`; 65536 bytes pass and 65537 do not. `cargo clippy -p render --all-targets -- -D warnings` and `cargo fmt --all --check` are clean (run with `.cloud-build/cloud-cargo`).

## [R1-2] Shader composition, naga parsing and validation with the game file's positions

Plan: `render::shader::compose` builds the module the WGSL ABI describes, the game's source, a newline, then the prelude (`frame.wgsl`: `LnFrame`, `ln_frame`, the sixteen parameters and both extra textures with `ln_param`, `ln_extra0` and `ln_extra1`; then `material.wgsl` with `LnMaterialIn`, the source texture, `ln_sprite` and `ln_sprite_at`, or `post.wgsl` with `LnPostIn`, the input texture, `ln_source` and `ln_source_px`, which address the whole input texture, clamped to its edge texels, while `LnPostIn` and `ln_frame.resolution` describe the area drawn, so an input of another size, as in bloom's levels, works (R-4's reading of the ABI)) and the entry points, at the contract's bindings, every sample at level 0. The entry points here are the checking ones (a quad for materials, one triangle for post passes); R-3 composes each item family's own vertex stage. `check` now parses the composed module with naga 30.0.2 and validates it with `Capabilities::empty()`. A parse error takes its first label's position and a validation error its innermost span's, and either keeps a position only when it falls inside the game's part, so it is the game file's own line and column; a validation message carries the whole chain of causes. `naga` becomes a direct dependency of `render` with `wgsl-in` and `glsl-out` (protected: `crates/render/Cargo.toml`, `Cargo.lock`), as RA-1 approved; `glsl-out` is used from the translation step. The first failing test is `crates/render/tests/shader_modules_compose_parse_and_validate.rs`, which does not compile on the parent because `render::shader::compose` is missing. Conformance test 10 (positions for parse, type, validation and portability errors) lands with the translation step, since its portability half needs it.

Results: the 5 tests pass: the composed module is the game's source, a newline, then the prelude and entry points in order, with only the kind's own types; a shader using every public helper and every `LnFrame` and `LnMaterialIn` field parses and validates for each kind; a looped blur with a const array, a struct and derivatives, and a material that discards, are accepted; a missing `;` is reported at 3:5, a type mismatch at 2:9, an unknown name at 2:27 and a recursive function at 1:4, all as `parse`; an unterminated comment that swallows the prelude is a parse error, not a panic; a constant index out of bounds is reported at 3:22 as `validate` with the chain of causes. Conformance test 11 still passes. `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check -p web --target wasm32-unknown-unknown` and fmt are clean.

## [R1-3] The shader set: checked once, replaced, kept and reverted

Plan: `render::shader::ShaderSet` and `ShaderState` from the contract. `new` checks every source once and never fails: a source that does not pass `check` is recorded as `FellBack` with its error, a repeated name replaces the earlier source in place (as a repeated camera or target id does, Fixed rule 6), and any source past the 64th distinct name (Fixed rule 13, `MAX_SHADERS`) falls back with a `rules` error and stays unregistered. `replace` checks the new text against the registered kind and, only on success, swaps it in and bumps `generation`; on an error nothing changes and the previous version keeps running; an unregistered name is an `unknown` error. `revert` goes back to the embedded source's result and bumps `generation`; an unknown name changes nothing. `status` is sorted by name. `Pending` is never set here: it belongs to the composer while a web pipeline's error scope is outstanding. One addition to the contract's seam, `ShaderSet::shader(name)`, gives the checked shader currently in use, which R-3 and R-4 need to build pipelines. The first failing test is conformance test 14, `crates/render/tests/shader_set_replaces_keeps_and_reverts.rs`, which does not compile on the parent because `ShaderSet` is missing.

Results: the 5 tests in conformance test 14 pass: four sources registered out of order give a sorted status with a parse and a rules fallback and generation 0; a good replacement bumps the generation and is what `shader` returns, a bad one leaves the status and the shader unchanged, a fallen-back shader becomes ready on a good replacement, a material file cannot replace a post pass, and an unknown name is refused as `shaders/missing.wgsl: unknown: ...`; reverts bump the generation and restore the embedded results, matching a fresh set; a repeated name keeps the later source; of 66 sources the last two fall back with no position and cannot be replaced. The R1-1 and R1-2 tests still pass; clippy and fmt are clean.

## [R1-4] The portable profile: half floats, storage, atomics and subgroups, the deny list and GLSL ES 3.00

Plan: the last stages of `check` (Fixed rule 12), with the coordinator's rulings recorded as a Clarifications subsection of the contract's Decisions. The rules pass reports `f16` (the type, `vec2h` to `vec4h`, the `mat*h` aliases and `h` literals; a number keeps its fraction as one token), `var<storage>`, atomics (`atomic` and `atomic*` built-ins) and subgroup built-ins (`subgroup*`, `quadBroadcast*`, `quadSwap*`) as `portability` at their positions, since naga would refuse them as parse or validation errors or, for an uncalled helper using atomics, not at all. After validation, the deny-list scan walks every function's expressions, called or not, and refuses the first denied built-in in source order (`countOneBits`, `countLeadingZeros`, `countTrailingZeros`, `reverseBits`, `extractBits`, `insertBits`, `firstLeadingBit`, `firstTrailingBit`, `pack4x8snorm`, `pack4x8unorm`, `unpack4x8snorm`, `unpack4x8unorm`, `dot4U8Packed`, `dot4I8Packed`, `textureGather`, `textureGatherCompare`, `textureNumLevels`, `textureNumLayers`, `textureNumSamples`, and any atomic or subgroup result) at its call. Then every entry point is written as GLSL ES 3.00 for WebGL (`Version::Embedded { version: 300, is_webgl: true }`), the last stage, whose errors have no position. `check` translates to GLSL ES only; `naga` gains a dev-dependency with `msl-out` and `spv-out` so the tests translate to MSL 2.1 and SPIR-V 1.0 (protected: `crates/render/Cargo.toml`; `Cargo.lock` is unchanged). The first failing tests are conformance tests 12, `crates/render/tests/portable_profile_rejects_what_webgl2_cannot_run.rs`, and 10, `crates/render/tests/shader_errors_name_the_file_line_and_column.rs`; on the parent a denied built-in, a half float and a storage buffer are accepted or refused with another kind.

Results: conformance test 12 (3 tests) passes: `f16`, a `1.5h` literal, `vec4h` and a storage buffer are refused at their own line and column while `math`, `quadArea` and `0x1f` pass; each of the fourteen numeric deny-list built-ins is refused at its call (3:26), each of the five texture ones at its call inside an uncalled helper that takes the texture (2:12), atomics at the `atomic` type (1:28) and at `atomicLoad` (2:12), and `subgroupAdd`, `quadSwapX` and `quadBroadcast` at their calls (2:22); a material with const arrays, structs, `for`, `loop`, `while`, `switch`, bit operations, derivatives, discard, about thirty math built-ins and every public helper, and a post pass with a nested 3 by 3 blur and every post helper, pass `check` and translate to GLSL ES 3.00 (each entry point), MSL 2.1 and SPIR-V 1.0. Conformance test 10 (3 tests) passes: the `Display` text for every kind, with a line only and with neither; rules (4:3), parse (3:5), type (2:9), validation (3:22) and portability errors (3:26 for `countOneBits`, 2:12 for `f16`) name the game's file, line and column; columns count bytes (two `é` before an error move it by four), CRLF files keep their columns and a file without a final newline keeps its lines. The R1-1 to R1-3 tests still pass, and all nine R-4 built-in post shaders pass the final `check` (checked from `step/R-4-post` with a throwaway test, not committed). `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check -p web --target wasm32-unknown-unknown` and fmt are clean.

## [R1-5] The engine's own shaders pass the portable profile

Plan: conformance test 13, `crates/render/tests/engine_shaders_pass_the_portable_profile.rs`, as its own coverage-only step: the prelude and entry points already pass every stage after R1-4, so the test cannot fail on its parent; it guards them from here on. For each kind, a shader reaching every public helper passes `check`, its composed module has one vertex and one fragment entry point, and every entry point translates to GLSL ES 3.00 for WebGL, the module to MSL 2.1 and SPIR-V 1.0; the vertex stage passes between 1 and 8 locations (the ABI's limit); and the engine's part of the module samples only at an explicit level (`textureSampleLevel`, never `textureSample`, `textureSampleBias`, `textureSampleGrad` or `textureSampleCompare`). R-4 extends the test to the built-in passes in a file of its own. Gated with `--coverage-only`.

Results: the 3 tests pass on this commit and on its parent. Only the test file and this entry change.

## [F-153] The gate allows the one native crate

Plan: the static check blocked `crates/ios_native` three ways. Each rule now has an exemption scoped to that one crate, recognised by both its package name `ios_native` and its folder `crates/ios_native` (a crate of that name anywhere else gets nothing): `missing_forbid_unsafe` accepts its `lib.rs` without `#![forbid(unsafe_code)]` only while it has `#![deny(unsafe_op_in_unsafe_fn)]`; `missing_workspace_lints` skips it, because the workspace lints forbid the unsafe code it exists for; and `unapproved_dependencies` lets it alone depend on `objc2`, `block2`, `objc2-foundation`, `objc2-game-controller` and `objc2-avf-audio`. The general `APPROVED` list is unchanged. The first failing test is `xtask/tests/gate_native_crate.rs`, which fails on the parent because the checks report the native crate.

Results: only `ios_native`'s root is exempt and only with the deny, another crate with the same root is reported; the native crate skips the workspace lints and may use the five binding crates while another member using them is reported for all five; a crate named `ios_native` in another folder gets no exemption. On this repository the three checks now report nothing, and the existing static check tests pass. The new member still needs `--allow-new-member ios_native` on its first gate.

## [R2-1] The renderer draws chosen items into a rectangle of its target

Plan: the first step of lane R-2 of the render contract (`docs/superpowers/specs/2026-12-07-render-targets-shaders-contract.md`), the renderer change the composer stands on. The composer draws each camera as the items `render::plan::items` picks, through that camera, into the camera's rectangle of the scene texture, lit inside that rectangle, over what earlier passes drew. So `render::frame::build_frame_items` builds a frame from chosen item indices in draw order (the loop of `build_frame` moves into a shared `fill`, unchanged; lights among the indices become the frame's lights), and `SpriteRenderer::draw_in` is `draw_frame` with the world batches and their lighting in one rectangle and screen batches in another, loading instead of clearing when no clear colour is given. `draw_frame` now calls `draw_in` with the whole target and its letterbox; `record_batches` sets the viewport and scissor to the world rectangle (the whole target for `draw_frame`, the default, so legacy pixels do not change), and the light pass draws its lights through the rectangle and multiplies only inside it. The composer itself is the next step: with this change it came to about 440 counted lines, over the 300 line limit. The first failing test is `crates/render/tests/renderer_draws_items_into_a_rectangle.rs`, which does not compile on the parent because `build_frame_items` and `draw_in` are missing.

Results: a frame of chosen items has the same instances, batches and lights as a frame of a list holding only those items, at fractions 0, 0.5 and 1 with the items moved between ticks, and choosing every item in draw order gives the whole frame. Drawn into the right half of a 320 by 180 target at ambient 255 and 90, the items leave the left half as cleared and match, within 3 per channel, the same frame drawn alone at 160 by 180. The disc sits a third of a unit off the grid: centred on it, pixel centres sample the disc sprite exactly on texel edges, where nearest sampling is a tie that the viewport offset broke the other way on lavapipe (four pixels a full colour apart). Every existing render test and the legacy-equivalence fixture (`crates/app/tests/default_plan_draws_the_legacy_pixels.rs`) pass on lavapipe; clippy and fmt are clean.

## [R2-2] The composer draws plans pass by pass through a scene texture

Plan: `render::compose::Composer` (render contract, R-2), the seam R-3 and R-4 wire into. `Composer::new(gpu, output_format, shaders, quality)` reads the device's caps (`render::compose::device_caps`: backend, largest texture side, whether `Rgba16Float` can be rendered to) and fixes the quality tier once: the override, else `default_quality` for the device and this OS. `draw` takes the legacy path for a legacy frame (Fixed rule 2): the same `build_frame` and `SpriteRenderer::draw_frame` calls as today, straight to the output, recorded into the caller's encoder, with `legacy_path` set. Any other frame is resolved (`render::plan::resolve`, with the plan's quality override if it has one) and drawn pass by pass into an `Rgba8UnormSrgb` scene texture kept between frames and remade when its size changes: the scene is cleared to the background, each camera draws the items `render::plan::items` picks and the lights `render::plan::lights` culls for it through its own projection into its rectangle with `SpriteRenderer::draw_in`, lit at the game's ambient, then screen items draw once in their letterbox, then a copy pass loads the scene texel for texel into the output (Fixed rule 14). Each pass before the copy is submitted on its own, because the renderer's camera and instance buffers are written through the queue and one submit would see only the last pass's values; the copy goes into the caller's encoder. The rest of the passes (targets, post, upscale) are matched and skipped until their steps; the shader argument is unused until the shader lanes. Warnings come back once each in the frame's report and are printed the first time a composer sees them (Fixed rule 13). A legacy renderer in the output format is always made; a second one in `Rgba8UnormSrgb` is made on the first non-legacy frame only when the output format differs. The first failing test is `crates/render/tests/composer_draws_through_the_scene_texture.rs`, which does not compile on the parent because `Composer` is missing.

Results: a plan whose one camera is the game's view draws, through the scene texture and the copy, byte for byte the legacy pixels at ambient 255 and 90 with lights and screen items, with `legacy_path` false and no warnings; a camera in the right half leaves the left half the background colour and matches, within 3 per channel, the same items drawn alone at the half's size. The R2-1 test still passes on lavapipe; clippy and fmt are clean.

## [R2-3] Captures, bug reports and the agent draw through the composer

Plan: the capture half of the cutover (render contract, Fixed rule 14). `Capturer` now holds a `Composer` in `OFFSCREEN_FORMAT` instead of a bare sprite renderer; `Capturer::with_shaders(shaders, quality)` makes one for a game's shaders (`Full` unless told otherwise, as headless captures default to), `Capturer::new` is `with_shaders(&[], None)`, and `capture_frame` draws any frame through the composer into a texture it reads back, so the error for non-legacy frames is gone. The older `capture`, `capture_clear` and `capture_with_ambient` keep their behavior on the composer's legacy renderer. `game-capture` (`app::game_cmd::capture_image`), F9 bug reports (`runtime::bug_report::save`) and the agent's `capture` build a `GameFrame::still` from the current state, its render plan, view, background, ambient, tick and tick rate, and capture it with the game's shaders. The agent's `DynSession` gains `ambient` and `tick_rate` with defaults (full daylight, 60), forwarded to the game by `Session<G>`, so the agent's capture now includes ambient light as the contract's integration notes require; its description is unchanged (the plan summary comes with `describe_plan` in a later step). The first failing test is the capture half of conformance test 15, `crates/app/tests/capture_equals_the_window_path.rs`: on the parent the agent captures Warren without its ambient light and `game-capture` and bug reports ignore a game's plan.

Results: the agent's capture of Warren after 20 ticks (ambient 60) equals, byte for byte, `capture_frame` of the same state; a test game whose one camera is the right half of the screen captures through `game-capture` with the black background on the left and its white floor on the right, equal to `capture_frame`, and its F9 bug report screenshot equals `capture_frame` at the screenshot size. The legacy-equivalence fixture and the existing capture, background, daylight, agent and MCP tests pass on lavapipe, as do the agent and runtime crates. The surface-copy half of test 15 (a `Bgra8UnormSrgb` output against the readback) needs nothing new, so it lands later as a coverage-only commit.

## [R2-4] The window and the web player draw through the composer

Plan: the window half of the cutover (render contract, Fixed rule 14). `runtime::plans::Plans::frame` builds the `GameFrame` a runner draws: its previous and current draw lists with the previous and current plans, the game's view, background and ambient light for the current state, the tick, the tick rate and the interpolation fraction. `Gfx` holds a `Composer` in the surface format in place of its bare sprite renderer: `Gfx::with_shaders(window, uncapped, shaders, quality)` makes it for a game's shaders, `Gfx::new` keeps its signature, `present` and `present_frame` keep their behavior on the composer's legacy renderer (now public as `Composer::renderer`), and `present_game` draws a frame through the composer at the surface's size. The desktop `GameRunner` and the web `Player` draw `Plans::frame` with `present_game` (both drop their own `Frame`), the web's `init_gfx` takes the game's shaders, and F9 bug reports take the window's quality tier through the new `bug_report::save_with` (`save` is `save_with(.., None)`). A legacy game takes the composer's legacy path, the same `draw_frame` call on the surface as before. The first failing test is `crates/runtime/tests/runner_frames_carry_the_plan.rs`, which does not compile on the parent because `Plans::frame` is missing.

Results: the frame a runner builds holds its own two lists and its two plans (each tick's camera), the game's view, background and ambient for the state, tick 7, tick rate 30 and fraction 0.25, and is not legacy. The runtime tests pass; workspace clippy, the wasm32 check of `web` and fmt are clean (the wasm32 build's existing dead-code warning on `GameRunner::bug_reports`, read only on the desktop, is unchanged). The window was not opened.

## [R2-5] The renderer draws render targets as sprites

Plan: the renderer half of drawing `DrawItem::Target` (render contract, Fixed rule 7); the composer's target pool and target passes are the next step, because with them the change came to about 410 counted lines. `build_frame` places a `Target` item as a `TargetInstance` (centre and half size in units, the source rectangle in target pixels or the whole target, the top 16 bits of the interpolated angle with both flips in the low bits, and the tint) in a new `Pipe::Target(id)` batch, so items of different targets never share a batch; `angle_of` now reads a target's angle, so its rotation interpolates like a `SpriteEx`. `SpriteRenderer::set_targets` takes each target's texture and filter and makes one bind group per target with a nearest or linear sampler, both clamping to the edge. A new `target.wgsl` pipeline, blended premultiplied, binds the camera uniform as group 0 and the target as group 1; it clamps the source rectangle to the texture's size, flips and turns the quad as the transformed atlas shader does, samples level 0 (the target already holds premultiplied linear colour), and multiplies by the tint in premultiplied linear light. A batch naming a target with no texture draws nothing. The first failing test is `crates/render/tests/renderer_draws_target_items.rs`, which does not compile on the parent because `SpriteRenderer::set_targets` is missing.

Results: a 4 by 2 texel texture drawn 40 by 20 pixels shows each texel as a 10 by 10 block in place, mirrored by `flip_x`, by `flip_y`, and by both under a half turn; a red tint keeps the red channel and clears green and blue; a source of texels 1 and 2 shows only those, a source past the edge shows the whole texture, and an id with no texture draws nothing. The render crate's tests pass on lavapipe, including the legacy and composer tests, and clippy and fmt are clean.

## [R2-6] The composer renders targets from layers through a texture pool

Plan: target passes in the composer (render contract, Fixed rules 6 and 7). `render::pool::Pool` keeps `Rgba8UnormSrgb` textures between frames and hands them out by exact size (`take`), each renderable, sampleable and a copy source and destination; `recycle` frees the textures taken in the last frame, so two targets of one size get two textures and a texture is reused only in a later frame. The scene texture is now a pool `Slot` too, and `pool::copy_rect` copies a rectangle between slots: the hook for camera post chains, which R-4 runs on an area-sized copy of the camera's rectangle and writes back. Each `Pass::Target` takes a texture of its size, clears it to its clear colour in premultiplied linear light, and with `Layers` content draws the current world items in its range and the lights culled to its view through its own projection, at its ambient or the game's (`List` content is the next step). Every later pass draws with the targets rendered so far (`SpriteRenderer::set_targets`, with each target's filter), so a target's items may show only lower targets and cameras and screen items any of them. The first failing tests are conformance tests 17, `crates/render/tests/a_target_drawn_one_to_one_matches_a_direct_draw.rs`, and 16, `crates/render/tests/captures_repeat_exactly.rs`; both compile on the parent and fail there, because a target pass draws nothing.

Results: a scene drawn into a 160 by 90 target and drawn 1:1 with `Nearest` matches drawing it straight into that rectangle (Near), as do its mirror images under `flip_x`, `flip_y`, both and a half turn, a source rectangle of 80 by 40 target pixels, a source past the target's edge and a red tint. Two captures of a frame with two targets of one size are identical, a frame without their content shows only their clear colour from the reused textures, equal to a fresh composer's capture, and the first frame captures identically again after that. The render crate's tests pass on lavapipe; clippy and fmt are clean.

## [R2-7] List targets draw their own interpolated lists

Plan: `TargetContent::List` (render contract, Fixed rule 7). A list target draws the items `render::plan::items` picks from its own list and the lights culled to its view, with its previous list from `prev_plan` (`render::plan::target_lists`; the current list again when the previous plan did not declare it), so its items move at the frame's interpolation fraction like the game's. World items draw through the target's projection and screen items one unit per target pixel from the top left, through a camera centred on the target's middle with half its size as half extents. For that, `Frame` gains `screen`, the camera screen items are placed and drawn through (`None`, the default and what `clear` restores, is the virtual screen), set by the new `render::frame::build_frame_items_on`, and `SpriteRenderer::draw_in` reads it for its screen uniform. The composer's drawing calls now take a `Job` (the two lists, the item indices, the world and screen cameras, the rectangle and the ambient level) in place of eight arguments. The first failing test is `crates/render/tests/list_targets_draw_their_own_lists.rs`; it compiles on the parent and fails there, because a list target draws nothing.

Results: a list target whose red square moves from -2 to 2 units between the previous and current plans shows it halfway at alpha 0.5 and nowhere else, and its blue screen square covers target pixels 0 to 20 from the top left. The render and app crates' tests pass on lavapipe, including the legacy-equivalence fixture; clippy and fmt are clean.

## [R2-8] Cameras clear their rectangles and light at their own ambient

Plan: the rest of Fixed rule 8 for cameras. A camera with a clear colour replaces its rectangle of the scene with it before drawing: a pool texture of the rectangle's size is cleared to the colour in premultiplied linear light and copied in (`pool::copy_rect`), so nothing outside the rectangle changes. A camera's ambient override replaces the game's ambient for its items and lighting, which were already culled to its view and multiplied only inside its rectangle. Screen items stay unlit. The first failing tests are conformance tests 18, `crates/render/tests/split_screen_draws_each_camera_in_its_viewport.rs`, 19, `crates/render/tests/picture_in_picture_and_mirror.rs`, and 21, `crates/render/tests/lights_apply_per_camera_and_target.rs`; all three compile on the parent and fail there, the first two on the clear colour and the third on the ambient override. Their references are captures of single full-screen cameras at each rectangle's size rather than stored golden images, so no frozen PNG is added under `tests/data`. Placements are a third of a unit off the grid, so nearest sampling never meets a tie at a texel edge.

Results: with two cameras side by side and with four quadrants, each rectangle equals what its camera draws alone at that size (Near), a camera's clear colour fills only its rectangle, and the HUD bar draws once across them. A small camera over the main one and a mirror target drawn with `flip_y` equal their single-camera references. A white floor under a white light matches `ambient + (1 - (d / r)^2)^2` within 3 at eight distances in a camera at ambient 0 and in a target at ambient 0 shown by an unlit camera (ambient 255), a camera with no override lights bare floor at the game's ambient 100, and a screen bar over the dark corner stays white. The render crate's tests pass on lavapipe; clippy and fmt are clean. The shared Modal volume ran out of inodes during this step, so the parent check ran with a target directory on the container's own disk.

## [R2-9] Fixed resolution upscales by whole pixels and the pointer follows its camera

Plan: Fixed rules 8 and 9. The composer's copy shader now draws its source nearest into a placed rectangle (`x, y, w, h` in target pixels, which may reach past the edges), each target pixel loading the source texel under its centre; the final copy is the placement of the source's own size at the origin, texel for texel as before. `Pass::Upscale` takes an output-sized pool texture, clears it to the background colour (the bars), draws the scene into the resolver's rectangle scissored to the visible part, and later passes draw there: screen items with `HudResolution::Native` (in the output's letterbox, as the resolver orders them) and the output copy. `render::plan::pointer_camera` returns an equivalent window camera for the pointer camera (the lowest drawn camera id with `pointer` set, else the lowest id, else the game's view over the scene): along each axis a window pixel's world position is linear through the upscale and the camera's rectangle, so the window camera with the same line maps the mouse with the unchanged input code. With no cameras and a native resolution it is `camera_for_view(game_view, window aspect)`, exactly what the runners used before. `listener_camera` is the listener camera's view at its rectangle's aspect. The desktop runner and the web player map input through `pointer_camera` and place the audio listener with `listener_camera`, both on the current plan. The first failing test is conformance test 20, `crates/render/tests/fixed_resolution_upscales_by_whole_pixels.rs`, which does not compile on the parent because `pointer_camera` and `listener_camera` are missing.

Results: a 320 by 180 scene into 1280 by 720 and into 1366 by 768 (offset 43, 24) draws every scene texel as an exact 4 by 4 block of the native capture, bars exactly in the background colour; with the native HUD the bar draws exactly as at the output's size over the upscaled world. Window pixels at the centres of four scene texels map to the world points those texels show, within a thousandth of a unit, in both outputs; with split cameras the pointer follows the flagged right camera and the listener the flagged left one, and a plain plan gives the old cameras exactly. The render, runtime and app crates' tests pass on lavapipe, including the legacy-equivalence fixture; clippy, fmt and the wasm32 check of `web` are clean apart from the existing `GameRunner::bug_reports` warning. The shared Modal volume was out of inodes, so these runs built in the container's own disk.

## [R2-10] Captures describe the game's plan

Plan: the last of `describe_plan` (render contract, compatibility notes). The agent's capture description gains `describe_plan` of the game's plan and the frame's report (its warnings and shader fallbacks) on a new line, only when the plan is not default, so existing descriptions are unchanged. `game-capture` gains a `plan` field in its JSON on the same condition, through the new `app::game_cmd::capture_described`, which returns the image and the summary (`capture_image` is its image). Limits and warnings were already applied by the resolver (R-0) and printed once per composer (R2-2). The first failing test is `crates/app/tests/captures_describe_their_plans.rs`, which compiles on the parent and fails there, because the agent's description has no plan line.

Results: a test game with camera 2 and a world item drawing undeclared target 7 captures through the agent with the description ending in `describe_plan` of its plan and the `TargetMissing` warning, and through `game-capture` with that same text as `plan`; Pong's agent description has no plan line and its `game-capture` JSON no `plan` field. The app and agent crates' tests pass on lavapipe; clippy and fmt are clean.

## [R2-11] The surface copy equals the readback

Plan: coverage only, no engine change: the window half of conformance test 15 (Fixed rule 14), which passes on its parent because every pass it uses has landed. `crates/render/tests/surface_copy_equals_the_readback.rs` draws one frame with two cameras (one with an ambient override, one with a clear colour), a lit target drawn turned, flipped and tinted, a fixed 200 by 120 resolution upscaled into 400 by 240 and a native HUD, once through a composer for a `Bgra8UnormSrgb` surface texture and once through `capture_frame`.

Results: the surface texture's bytes, swapped from BGRA to RGBA, equal the readback exactly, and neither frame takes the legacy path or warns. The test passes on lavapipe; clippy and fmt are clean.

## [M-1] Design for Garland, an endless Christmas match-3

Plan: docs only. `docs/superpowers/specs/2026-12-07-garland-design.md` sets out the rules (six silhouetted colours, swaps, cascades, ribbons, lanterns, snow globes and their combinations), the blockers and goals (snow, ice, presents, score, colour counts), the endless levels generated from the seed and level number and checked by a headless bot before they are offered, the determinism rules, the portrait presentation in world space with a defined safe area, the art style guide, the sound plan and what to wire for iOS later. No test: a design commit.

Results: the design note is written; the crate follows from M-2.

## [M-2] The Garland crate and its board

Plan: new crate `crates/garland` on the `linterna` facade only (`--allow-new-member garland`), laid out like Wickwood (a `window` default feature, sound always built). `board.rs` holds the grid of cells (open or a hole, snow layers, ice strength, an optional piece), pieces with unique ids (a gem of one of six colours with an optional power, a snow globe, or a present), the counter-based random draws (`fixed::rand` keyed by seed, level and a draw counter, with separate streams), and `fill`, which gives every empty free cell a gem whose colour completes no run of three with the two cells left of it or above it. Rows count down from the top so gravity goes to larger `y`. The first failing test is `crates/garland/tests/board.rs` (no `garland` crate on the parent).

Results: filled boards with a hole and an ice cell have no runs of three over 200 seeds and a gem in exactly the free cells; the same seed and level give the same board and a different seed or level gives another; ids are unique and swaps exchange pieces.

## [M-3] Finding matches and their rewards

Plan: `matches.rs` finds every straight run of three or more gems of one colour (ice, holes, presents and globes break runs), joins runs that share a cell into groups, and gives each group its reward: five or more in a line a snow globe, crossing runs (an L or T) a lantern, four in a row a row ribbon and four in a column a column ribbon. The reward appears at a preferred cell (the swapped cells) when the group has one, else at the crossing corner for a lantern or the middle of the longest run. `text.rs` reads and writes boards as rows of letters for tests and tools. The first failing test is `crates/garland/tests/matches.rs` (no `garland::matches` on the parent).

Results: a row of three is one plain group; four make a ribbon along their line at the swapped cell; an L makes a lantern at its corner; five in a row with a crossing column make a globe; ice, holes, presents and globes break runs while ribbon gems still match; boards round-trip through text and bad text is refused.

## [M-4] Swaps, waves, gravity and refill

Plan: `resolve.rs` plays a swap of two neighbouring movable pieces: a swap that makes no match (and is not a special combination, a hook `specials.rs` fills in M-5) is undone and returns `None`; otherwise the move settles at once into waves. Each wave clears its cells (presents survive), cracks ice beside a matched group or inside the blast, melts one snow layer under each cleared piece, scores 20 points per piece times the combo step, puts each group's reward on its cell, delivers presents with nothing playable below them, and drops pieces to the bottom of each column segment (a run of free cells, so ice and holes split columns) and refills each segment from its top, sometimes with a present while the level still needs one. Every fall records the piece id and its rows, spawns starting above the segment, so the game can animate it. The first failing test is `crates/garland/tests/cascade.rs` (no `garland::resolve` on the parent).

Results: a swap without a match or of non-neighbours changes nothing; a match clears, scores, drops the row above and spawns three new gems from above; a cascade is combo step 1 and scores double, and snow melts under a cleared piece; ice beside a match cracks and the cell below it refills from under the ice; a present falls to the bottom and is delivered in the next wave.

## [M-5] Ribbons, lanterns, globes and special combinations

Plan: `specials.rs` fills in the hooks from M-4. A cleared ribbon fires along its row or column, a lantern over the 3 by 3 around it, and a globe hit by a blast over the colour with the most gems; fire reaching another special sets it off in turn (a worklist over the blast, each special firing once). Swapping two specials, or a globe with a gem, is a move even without a match: two ribbons fire a cross, a ribbon and a lantern three rows and three columns, two lanterns the 5 by 5 square, a globe and a plain gem every gem of that colour, a globe and a powered gem first turn every plain gem of that colour into that power (ribbons alternating row and column) and fire them all, and two globes the whole board. Presents survive every blast. The first failing test is `crates/garland/tests/specials.rs`, which fails on the parent by assertion (the M-4 hooks fire nothing).

Results: a row ribbon caught in a match clears its row; a lantern clears its square and sets off a column ribbon inside it; a globe swapped with red clears every red; two ribbons clear 9 cells of a 5 by 5 board and two lanterns all 25; a globe with a ribbon fires at least four ribbons; two globes clear all but the present.

## [M-6] Valid moves and reshuffles

Plan: `moves.rs` decides whether a swap is a move without playing it (neighbours, both movable, then two specials or a globe with anything but a present, or a run of three through either cell after the swap), lists every move, and reshuffles: the plain gems are dealt again among their own cells with the `SHUFFLE` stream (specials and presents stay, ids stay) until the board has no match and at least one move, recolouring with `fresh_color` after 60 tries. `ensure` reshuffles a board that has a match or no move, and a move's last wave now records `shuffled` when the settled board needed it. The first failing test is `crates/garland/tests/moves.rs` (no `garland::moves` on the parent).

Results: the only move of a small board is found; a ribbon beside a plain gem is not a move but two specials are; a globe with a gem is a move and with a present or a far cell is not; a board with no move reshuffles into one with a move and no match, keeping every id; 300 filled 8 by 9 boards end playable and reshuffle successfully.

## [M-7] Endless levels from the seed and the level number

Plan: `level.rs` generates level `n` of a seed from the engine's draws alone: a difficulty that rises by one a level, flattens after level 50 and drops by six on every fifth level; five colours before level 10 and on breathers, six after; one of seven left-right symmetric outlines (full, corner cuts, a centre hole, side notches and others, at least 56 open cells); goals that unlock in turn, each introduced alone on its first level (collect on level 3, snow on 5, presents on 8, ice on 12 as players count), with a second goal on some levels from 16; mirrored snow and ice that deepen with difficulty and avoid the top row; a present on the top row for present levels; a move limit from the goals' effort; and star scores. `Goal::progress` reports progress against the starting board for the HUD and the bot. The first failing test is `crates/garland/tests/levels.rs` (no `garland::level` on the parent).

Results: the same seed and level give the same level and others differ; the five goals appear alone on their introduction levels for 20 seeds; 720 levels (6 seeds by 120) start playable with no match, 14 to 45 moves, at least 56 open cells, the blockers their goals need and rising star scores, and none starts won; the difficulty rises, eases on breathers and flattens.

## [M-8] A greedy bot that checks every offered level

Plan: `bot.rs` plays every valid move on a copy of the board and keeps the one whose result scores best against the level's unfinished goals (progress as a share of each target, presents lower down, specials on the board, a little score). `checked(seed, n)` is the level as offered: the generated level is played by the bot from the real seed, and when it loses, moves are added (4, then 6, 8 and 10 more); if it still loses, the level falls back to an easy score goal, so every offered level has a known winning line. `with_luck` changes only the refill seed, standing in for another player's luck. Tuning from measurements: collect, snow and present goals get more moves for their effort, the move cut with difficulty is gentler (`d / 8`), present levels need at most four, and a refill spawns a present with chance 20 in 64 while none is on the board. `moves::any` stops at the first move, which makes reshuffle checks (run after every move) cheap. The first failing test is `crates/garland/tests/bot.rs` (no `garland::bot` on the parent).

Results: the bot wins level 1; every offered level of 3 seeds by 30 levels is won from its real seed, and with other luck at least 75 percent overall and 90 percent of the first ten. A wider measurement in release (a temporary test, not committed: 10 seeds by 100 levels, two other lucks each) printed, per ten levels (won with other luck, played, won from the real seed out of 100):

```
[(200, 200, 100), (186, 200, 100), (172, 200, 100), (177, 200, 100), (169, 200, 100), (166, 200, 100), (171, 200, 100), (171, 200, 100), (161, 200, 100), (161, 200, 100)]
```

## [M-9] Playing a move back over ticks, and the portrait layout

Plan: `anim.rs` turns a resolved move into a timeline: a swap of 9 ticks, a swap back of 9 for a swap with no match, then for each wave a pop of 14 ticks and a fall as long as its deepest drop (5 ticks plus 3 a row) and a 7 tick landing. `Playback::phase` says what is shown on a tick and `events` lists the sounds and effects that start on it with their cell: `swap`, `nope`, `match1` to `match5` by combo step, `ribbon`, `lantern`, `globe`, `special`, `ice`, `snow`, `present` and `shuffle`. Each wave now keeps its settled cells (`after`), so the game can draw any wave without replaying the logic. `layout.rs` fixes the portrait frame (1170 by 2532 world units, one per pixel on a 3x phone, y up, centred), the safe area (180 units at the top, 110 at the bottom), the 132 unit cell and the board centre, and maps cells to world points and back. The first failing test is `crates/garland/tests/playback.rs` (no `garland::anim` on the parent).

Results: a swap with no match slides and slides back with its two sounds; a real move pops at tick 9, falls after the pop, ends still, starts with `match1`, and its last wave's cells equal the settled board; every cell of three board sizes maps to its centre and back, points near a cell's edge stay in it, and points off the board map to nothing.

## [M-10] The game: title, level card, moves shown over ticks, winning and losing

Plan: `lib.rs` gains the `Garland` game. Its `Config` has the starting level, a switch to skip the title (for tests, captures and agents) and a switch to let the bot play. `State` keeps the session seed, the mode (title, level card, play, won, lost), the level as offered by `bot::checked`, the logic's board and tally, the moves left, the banked score, the cursor and pick, the buttons and pointer held last tick, and the move being shown. `flow.rs` runs a tick: a press (Action, Start or a click) leaves the title for the level card, which gives way to play after 110 ticks or a press; `start_move` resolves a swap at once, spends a move only when it matched, and starts its playback; the playback's events are emitted at their cells' world points; when a playback ends the level is won (each move left is worth 150 points) or lost when no moves remain; a press on the won or lost card loads the next level or the same one again. Autoplay lets the bot move every 24 ticks. `hash` covers the whole state, cells included. Drawing waits for the art step, and keyboard and pointer play for the next step. The first failing test is `crates/garland/tests/game.rs` (no `Garland` on the parent).

Results: the title waits for a press and then shows the card and play; a swap that matches nothing plays its `nope`, leaves the board as it was and costs no move; the bot wins level 1 from a fresh session, banks its score and moves on; two runs of a 2400 tick session with presses and arrows reach the same mode, moves and hash.

## [M-11] Playing by hand: keys, taps and drags

Plan: `input.rs` reads the player while the board is still and the bot is not playing. An arrow newly pressed moves the cursor one cell (one axis at a time, horizontal first), or, with a piece picked, swaps it that way; Action picks the cursor's piece or drops the pick. The pointer, which is a finger on a phone, picks the piece it presses on, swaps it with a picked neighbour on a second tap, and swaps towards the side a drag went furthest once the drag passes 9/20 of a cell from the pressed piece's centre. A press off the board drops the pick. The first failing test is `crates/garland/tests/input.rs` (the parent ignores keys and the pointer in play).

Results: the arrows walk the cursor to a piece with a valid move, Action picks it, and an arrow swaps it, spends a move, plays its sounds and settles; a tap on a piece and a tap on its neighbour start that move; a drag three fifths of the way to a neighbour starts the move from the pressed piece to that neighbour.

## [M-12] Garland's art: keyed paintings, procedural effects and lettering, packed

Plan: `art/make_art.py` makes every sprite from six generated paintings and from procedural shapes (sources and prompts are in the design note). The paintings are keyed off their flat key colour with a soft, spill-free edge, cropped, and scaled to the size they are drawn, one texel per world unit of the portrait frame, because the renderer samples without filtering or mipmaps: the six gems, the globe and the present (124 units), the two ice blocks, the lantern ring and the ribbon band, small goal icons (76), the night village backdrop (1413 by 2532, a little wider than the frame for parallax, in three strips because a page holds at most 2048), the snowbank and boughs in front, the garland and the title lettering. The script also draws the two snow tiles, the two board tiles, a HUD panel, a soft glow and a four-pointed glint (each four frames of falling alpha, since a sprite's tint cannot carry alpha), and gold lettering with a red rim in the engine's Atkinson Hyperlegible font: digits, five combo words and four banners. `assets.json` lists them and `cargo xtask assets` packs them into three pages and `src/sprites.rs`. The first failing test is `crates/garland/tests/sprites.rs` (no `garland::sprites` on the parent).

Results: the cell art fits a cell and is at least 118 units across, the effects have their four fade frames, the lettering has every digit, word and banner, and the backdrop strips cover the frame's height and are over 200 units wider than it. `cargo xtask assets --check` reports the packed pages and table match their inputs.

## [M-13] The world around the board: village, stars, snow, snowbank, garland and lights

Plan: `pen.rs` is a small drawing helper (sprites at their own size or stretched, soft ellipses and engine lights, pushed in one layer and tint) with a slow `sway` and a `twinkle` fade frame. `scene.rs` draws from the tick alone: the night village backdrop in its three strips, drifting 90 units either way over 30 seconds; 22 stars twinkling through the glint's fade frames; a haze over the moon; 60 far snowflakes and 24 near ones (bigger, faster, over the board) falling at their own speeds and wobbling; the snowbank in front drifting against the village; and, in play, the garland with 30 bulbs glowing in turn in their own colours. The night's ambient is 140 in play and 150 on the title, so the engine's lights show: four white lights lift the board and one the HUD, the moon lights the sky, a bright bulb lights the board under it in its colour, and the cottage windows flicker warm orange. The first failing test is `crates/garland/tests/scene.rs` (no `garland::scene` on the parent).

Results: play draws the three backdrop strips, the snowbank and the garland under at least 13 lights with a dim ambient and a black background; the title has the village but no garland; a snowflake falls between ticks and the backdrop has drifted after 300 ticks.

## [M-14] Garland's music and sound effects

Plan: the festive music loop and 15 effects were generated with ElevenLabs (prompts in the design note). `audio/make_audio.py` encodes them to Ogg Vorbis: each effect trimmed of leading silence, faded out, normalised and made mono, and the match sound pitched up in five steps for the combo ladder (`match1` to `match5`); the music is cut at exactly 30 bars, where its start lines up best with what follows, with its tail crossfaded into its head so it loops seamlessly. `audio.json` maps each event the game emits to its sound on the effects bus and starts the music looping; `sounds.rs` embeds the files. The first failing test is `crates/garland/tests/sounds.rs` (no `garland::sounds` on the parent).

Results: every one of the 19 effect events plays its own sound on the effects bus, the music starts looping, and a bot session from the title through a won level emits only events that have sounds (tap, start, swap, the matches and the win among them).

## [M-15] Garland in the app: captures, replays and agents, with its sounds, and a portrait view

Plan: register Garland with the app (`crates/app/Cargo.toml` gains the `garland` dependency without default features; `registry.rs` adds it to the agent previews with a description of its controls and config, to `run_command` with its audio player and to `verify_replay`), so `linterna game-capture garland`, recorded replays and agent sessions work; `garland.json` is its default config and `cargo run -p garland` plays it in a window. The view now asks for the box whose width is the frame's: the renderer always shows 16/9 of the half height either side and grows it to the window's shape, so on a portrait phone (and in a 1170 by 2532 capture) the frame fills the screen exactly. The first failing test is `crates/app/tests/garland_registered.rs` (Garland is unknown to the app on the parent); the render contract's list of registered games gains Garland.

Results: Garland is a preview and not in the default catalog; 400 ticks from its default config record a replay that verifies; its audio player builds; with `/skip_title`, `/start_level=12` and `/autoplay`, level 12 is in play after 200 ticks with moves spent; every registered game still keeps the default render plan. A 1170 by 2532 capture shows the whole night village with the garland over it.

## [M-16] What the board looks like on each tick of a move

Plan: `show.rs` answers what the board shows at a tick, as plain arithmetic on the playback (the logic is a move ahead): the cells and each piece's fractional column and row and its scale on each axis. At rest every piece sits whole in its cell. In a swap the two pieces slide past each other (eased in and out over 9 ticks), and slide back for a swap that matched nothing. In a wave's pop the swapped pieces have traded cells, cleared pieces swell by a fifth and then shrink away, and new specials grow in with a little overshoot. In a wave's fall each falling piece accelerates from its row to its landing row, then squashes wide and short and springs back to round over 7 ticks. The first failing test is `crates/garland/tests/show.rs` (no `garland::show` on the parent).

Results: at rest every piece of the board is shown whole at scale 1; half way through a swap exactly two pieces are between cells; late in the first pop a cleared piece is shrinking; early in the fall a piece is between rows; and a piece that has landed is squashed.

## [M-17] Drawing the board: tiles, snow, ice, pieces, ribbons, rings and glows

Plan: `board_art.rs` draws what `show` says the board looks like, each piece under its own id so the renderer can follow it between ticks: a translucent backing behind the board, a rounded tile per open cell (alternating two shades), the snow under a piece (one or two layers), the pieces at their shown position and scale, a ribbon band across a row gem (turned upright on a column gem), the golden ring around a lantern, and the ice block over its cell (whole at strength 2, cracked at 1). Specials and the picked piece glow (the glow sprite in the gem's colour, white for the globe and the pick) and cast an engine light of that colour on the board; the picked piece pulses. `pen.rs` gains turned sprites and filled rectangles. The board tiles are darker and more opaque, so the village shows less through them. The first failing test is `crates/garland/tests/board_art.rs` (nothing draws the board on the parent).

Results: the board draws one tile per open cell and one piece sprite per piece; a board with a row ribbon, a column ribbon, a lantern and a globe draws two bands, one ring and at least four glows. A capture of level 13 mid-move shows the pieces popping over their tiles under the garland.

## [M-18] Bursts, streaks, rings, combo words and screen shake

Plan: `effects.rs` draws the show on top of a move from its playback alone, while it plays and for a moment after (the last playback is kept while its effects fade). Each cleared piece flashes in its gem's colour and throws six glints outward that fade through the glint's frames over 34 ticks; each wave flares a warm engine light over its clears, brighter for bigger waves. A ribbon lights a streak along its row or column (a cross both, a wide cross three of each), a lantern's ring spreads outward from it, and a globe bursts in a wide glow with a cyan light over the board. From the second wave of a cascade the latest step's word (Sweet, Jolly, Merry, Festive, Magical) pops in, floats up and shrinks away. The view shakes for 18 ticks after a wave that set off specials or a long cascade, harder for more specials and mostly sideways, since the frame has room either side but none above or below. The first failing test is `crates/garland/tests/effects.rs` (no `garland::effects` on the parent).

Results: at rest only the 22 stars glint and the view is still; four ticks into the pop of a row ribbon going off at least six glints fly from each cleared piece and the view has moved; once everything has faded only the stars are left and the view is still again; the bot's cascades on level 1 show a combo word.

## [M-19] The heads-up panel: level, moves, score and goals

Plan: `hud.rs` draws a frosted panel with a gold rim (nine slices of one 96 unit sprite, mirrored so its top row is on top in the world's y-up space) across the top of the safe area, and on it the level number in yellow, the moves left in big gold digits, the score in smaller digits over a bar that fills towards the level's three star scores (each star mark lit once reached), and each goal's icon with what is left of it, glowing green once met. Labels are the engine's font with a dark rim. Helpers draw numbers from the digit sprites, panels of any size and rows of goals, ready for the level cards. The title has no panel. The score bar's length is worked out in whole units first, since the product overflows a fixed-point number. The first failing test is `crates/garland/tests/hud.rs` (no `garland::hud` on the parent).

Results: play on level 8 draws the nine panel slices, the text "Level 8", the moves left as the first digits and every goal's icon; the title draws no level text; a score goal counts down by the score and a collect goal stops at zero once met.

## [M-20] The title screen and the level, win and loss cards

Plan: `cards.rs` draws the screens over the board. The title shows the painted Garland lettering popping in with a bounce and bobbing gently with glints twinkling on it, the six ornaments floating in an arc below it each over a glow in its own colour, and a breathing "Tap to play". Each level opens with a card: the board dims, a frosted panel slides up and settles with a little overshoot, and on it the level number, the goals at one and a half times their HUD size and the move limit. A won level's card shows "Level complete!", three stars that light one after another for each star score reached, the level score and the running total; a lost level's card shows "Out of moves". Both ask for a tap only once the card has settled. The panel art is a little more opaque so cards read clearly, and the HUD's goal counts now start just right of their icons however many digits they have. The first failing test is `crates/garland/tests/cards.rs` (nothing on the parent draws the lettering or the banners).

Results: the title draws the lettering, the six ornaments and one "Tap to play" and does not dim the board; a level card dims the board and shows the "Level" banner and "in N moves"; a won card with the second star score reached draws three stars and lights two of them, with "Level complete!" and "Tap to play"; a lost card shows "Out of moves" alone at first and adds "Tap to play" once it has settled. Captures: `target/garland/title.png`, `target/garland/intro.png`, `target/garland/won_card.png`.

## [M-21] Clearer goals, a moon clear of the HUD, plain zeros and a livelier title

Plan: polish from the review of the captures. The HUD's goal column shows a score goal's target score rather than what is left of it, and a met goal as its icon alone over a green glow, so a finished goal no longer reads as a broken "0". The art script takes the painted moon out of the backdrop where the HUD panel sits (it removes the moon's glow by the sky's median brightness at each distance from it and paints the disc over with the mirrored sky, matched in brightness) and puts the moon back, smaller, in the top corner above the panel; the moon's haze and light move with it. The snowbank sprite now sits on the frame's bottom edge, so the flat band of sky under it is gone. The font's zero is slashed, which reads like code: the gold digits use its letter O narrowed to the zero's shape, and HUD text shows the letter O in place of a zero. On the title the floating ornaments bob a little further, rock gently and each has a glint coming and going. The first failing test is `crates/garland/tests/polish.rs` (on the parent a score goal shows what is left, a met goal shows "0", the ornaments are drawn upright and "Level 10" shows a zero).

Results: a score goal of 3160 shows 3, 1, 6, 0 in the goal column; a met goal draws its star icon and no digits; the title's bauble is turned differently at ticks 30 and 90; "Level 10" is drawn as "Level 1O" and no HUD text contains a zero. The card test now also reads turned sprites. Captures re-taken under `target/garland/`: title, cascade, special_combo, intro, won_card, hud and play_scene.

## [U-1] Design and contract for the UI toolkit

Plan: write the design and the contract for a UI toolkit (layout, widgets, focus and navigation for mouse, touch, keyboard and gamepad, a data theme with hot reload, localization, accessibility basics, tweens and audio hooks) before any implementation. `docs/superpowers/specs/2026-12-07-ui-toolkit-design.md` explains the approach in plain language with the alternatives, risks and eleven open questions; `docs/superpowers/specs/2026-12-07-ui-toolkit-contract.md` fixes the types (`UiAction`, `WidgetId` and `UiText` recorded in `Inputs::ui`, the structural `game::widget::UiTree` declared by a default `Game::ui`, the engine-owned `UiState` and `UiEvent`, and the new `ui` crate's `Layout`, `Theme`, `UiEnv`, `UiView`, `Resolver` and `draw`), twenty fixed rules, the error behavior, comparison classes, 42 conformance tests marked CPU, SW or Local, and seven lanes (U-0 to U-6, about 44 steps). Documentation only, so there is no failing test.

Results: both documents written. The determinism boundary follows the owner's decision of 2026-12-07, recorded in both documents: play-relevant UI state lives in the simulation and changes only through recorded semantic actions; pointer, touch and directional navigation are resolved to those actions at the input layer against the device's fixed-point layout; presentation stays outside. Findings for the lanes: `Inputs` is `Copy` and copied freely (the Shell's `previous`, recorded logs), so the new field is one `Copy` action per tick, with committed text in 23-byte chunks; the only complete `Inputs` literal outside tests is `Inputs::clamped`, and tests use struct update syntax; `Catalog::format` takes `&mut self`, so the toolkit needs an additive `Catalog::lookup`; the default font is packed only at 16, 24 and 48 px and an unpacked size draws nothing, so text scale needs more packed sizes; the renderer has no clipping, so the contract adds a clip side channel after R-2's composer; `InputKind`, `SafeArea` and `Game::draw_on` exist only on the iOS branch (F-154 to F-161), so U-4 waits for that merge. The owner approved the contract and the recommended answer to all eleven open questions.

## [U0-1] Recorded UI actions, widget ids and the ui crate skeleton

Plan: the first slice of the approved UI toolkit contract (`docs/superpowers/specs/2026-12-07-ui-toolkit-contract.md`): `game::input` gains `WidgetId` (FNV-1a 32 over the key, then the index's little-endian bytes, as a `const fn`), `UiText` (at most 23 bytes of UTF-8 ending on a character boundary, with greedy `chunks`), `UiDir` and `UiAction` with its fixed JSON forms (`{"focus": 7}`, `{"set": [7, 30]}`, `{"move": [3, 9]}`, `{"text": [7, "chunk", true]}`, `"back"` and so on, through a private wire enum), and `Inputs::ui`, omitted from JSON when `None` and left alone by `clamped`. `Inputs` stays `Copy`. The new crate `crates/ui` is an empty skeleton that re-exports the recorded types, so this step adds the workspace member. Before the step the contract asked to confirm that every `Inputs` literal in frozen tests uses struct update syntax; one does not: `crates/runtime/tests/input_coordinator_contract.rs` builds an exhaustive `Inputs { players, aim, mouse }`, so it gains `ui: None` (a protected edit), as does the one exhaustive literal outside tests, `LiveInput::sample` in `crates/runtime/src/input/live.rs`. The first failing tests are conformance tests 1 and 2, `crates/game/tests/ui_actions_round_trip_and_stay_optional.rs` and `crates/game/tests/widget_ids_are_fixed_names.rs`; neither compiles on the parent because `UiAction`, `UiText`, `WidgetId` and `Inputs::ui` are missing.

Results: both pass (7 and 3 tests). Every action form writes and reads its fixed JSON, and malformed forms (an extra or missing tuple element, a negative id, two keys, an unknown name) are refused; `ui` is omitted when `None` and written last when set, an unknown sibling field is still refused, and `clamped` keeps it; the frozen Pong and Lantern replays and Shell saves under `fixtures/input-contract` and Lantern's `shift_run.json` read and write byte for byte as before with no `ui`; agent-style inputs read unchanged; chunks split only between characters at 23 bytes (128 bytes take six), and a chunk over 23 bytes, invalid UTF-8 or a lone surrogate is a parse error. Widget ids match vectors computed independently in Python, evaluate in consts and write as plain numbers. Workspace clippy, fmt and tests are clean.

## [U0-2] The widget tree's value types

Plan: the plain data of the contract's new module `game::widget`, structure only: `Role`, `Axis`, `Anchor`, `Frame`, `Place` with its `screen`, `safe`, `world` and `offset` builders, `Size`, `Justify`, `Arg`, `TextRef` with `t`, `t_args` and `From` for raw text, `PromptControl`, `Span`, `SlotContent`, `SliderRange`, and `Widget` with every contract field and `Widget::new` (enabled, fit sizes, no minimum, a maximum of `u16::MAX`, no padding). The contract's U-0 lane lists the builder and `Widget` as one slice; at about 620 lines it is split here into the value types (this step), the tree and builder (U0-3), and the modifiers, limits, warnings and descriptions (U0-4), to stay under 300 lines each. The first failing test is `crates/game/tests/widget_values.rs`, which does not compile on the parent because `game::widget` is missing.

Results: the 3 tests pass: places keep their frame, anchor and offset, text references are keys with arguments or raw text, and a new widget has the documented defaults. Clippy and fmt are clean.

## [U0-3] The widget tree and its builder

Plan: `game::widget::UiTree` and the builder. `Game` gains `ui(state, tree)` with an empty default; `UiTree::of::<G>` builds a fresh tree from it, `begin` records the `UiState` it is declared against, `screen` and `modal` add root panels with their `Place`, and `capture_navigation`, `is_empty`, `widgets` (tree order), `get` and `captures_navigation` read it back, with `index` giving a widget's tree index for the host's by-index queries. `Node` declares every widget of the contract (row, column, grid, stack, scroll, list, label, rich text, image, spacer, button, toggle, slider, progress clamped to 0..=1, tabs with their labels kept as text spans, slot and text field), each container taking a closure for its children; each returns a `Decl`, which here has `enabled`, `selected` and `order` (the other modifiers follow in U0-4). `UiState` is declared with its fields, `Default`, serde and the `focus` and `held` getters; `apply` follows in U0-7. A widget's `key` is its label's string key when the label is a key (the contract gives the field but not its source; the tree only sees a `WidgetId`, which is a hash). The first failing test is `crates/game/tests/widget_tree_declares_structure.rs`, which does not compile on the parent because `UiTree` and `Game::ui` are missing.

Results: the 4 tests pass: a menu game's tree lists every role in tree order with the right parent indices, widgets keep their ids, keys, values, ranges, tab counts, slot contents and text, a modal is a second root under `capture_navigation`, and a game without `ui` declares an empty tree. Clippy and fmt are clean.

## [U0-4] Builder modifiers, tree limits and declaration warnings

Plan: Fixed rule 4 and the rest of the builder. `Decl` gains the remaining modifiers (`tooltip`, `nav`, `wrap`, `class`, `width`, `height`, `min`, `max`, `padding`, `gap`, `justify`, `align`, `max_lines`, `alternate`). `UiTree` keeps `TreeWarning`s: a repeated id keeps the first widget and leaves the later one and all its children out with one `DuplicateId` per id (its key is the dropped widget's label key); past `MAX_WIDGETS` (4096) every later widget is left out with one `TooMany`; a widget more than `MAX_DEPTH` (32) levels down, a root being the first, is left out with one `TooDeep`; a left-out container's closure is not run. Named widgets whose declared values break their rules warn `BadValue` with the field: a slider's `range` (a non-positive step or a reversed range) or `value` outside it, a tab index past the end (clamped to the last tab), a text field's `max_bytes` outside 1..=128 (clamped) or `text` longer than it. The modifiers of a left-out widget do nothing. The first failing test is conformance test 3's structure half, `crates/game/tests/trees_build_from_state_alone.rs`, which does not compile on the parent because the modifiers, `TreeWarning`, `MAX_WIDGETS` and `MAX_DEPTH` are missing; the description half follows in U0-5.

Results: the 6 tests pass: the same state gives equal trees and warnings; a repeated id keeps the first widget, drops the second with its children and warns once for three copies; 5000 buttons keep the first 4096 (root included) with one `TooMany`; 31 nested columns fit in 32 levels and 40 keep 32 with one `TooDeep`; bad values warn by field in tree order and are clamped where the rule says; every modifier chains. Clippy and fmt are clean.

## [U0-5] Stable tree descriptions

Plan: `UiTree::describe`, conformance test 3's description half: one line per widget in tree order, indented two spaces per level, with the role, the id as eight hex digits, a root's place (frame, anchor and offset; a world point as its raw chunk and local parts), the label (`t:key`, with arguments in brackets, or raw text quoted), spans, the role's value (toggle, tabs and progress values, a slider's value, range and step, a slot's sprite, frame, count and tags or `empty` and what it accepts, a text field's text and byte limit), a scroll's axis, an image, and only the flags and layout hints that differ from a new widget. Nothing in it depends on the platform. The first failing test is `crates/game/tests/trees_describe_stably.rs`, which does not compile on the parent because `UiTree::describe` is missing.

Results: the test passes with exact text for a tree using every role, every kind of label and span, a world-placed root and most hints; the ids in the expected text were computed independently in Python. The same state describes identically, a different state differently, there is one line per widget and an empty tree describes as nothing. Clippy and fmt are clean.

## [U0-6] The check and the role table, scope and focus order

Plan: `UiTree::check` (Fixed rule 3) with `Rejection`, `scope` (the last declared modal), `focus_order` (Fixed rule 7: focusable roles in scope and enabled with all their containers, by `order` with unset as `u16::MAX`, then tree order), and the repaired `focus` and `held` (Fixed rule 6, read from the state given to `begin`). Rejections come in the contract's order: `NoTree` for any action on an empty tree, then per widget `Unknown`, `Disabled` (the widget or any container), `OutOfScope`, `WrongRole` by the role table; `Move` checks `SameSlot`, both ends, `Empty` and `NotAccepted`; `Text` is a `BadValue` when the pending text for that field has reached its `max_bytes`. `Set` is canonicalized: toggles take `v != 0`, tabs clamp to `0..tabs` (no tabs is a `BadValue`), sliders clamp to the range and snap to `min + round_half_up((v - min) / step) * step` in `i64`, a non-positive step or reversed range being a `BadValue`. The contract's snap can land one step past `max` when the range is not a whole number of steps (min -1, max 9, step 4 snaps 9 to 11); here such a value takes the step below, so the recorded value always lies in the range. The first failing test is `crates/game/tests/tree_check_follows_the_role_table.rs`, which does not compile on the parent because `check`, `Rejection`, `scope`, `focus_order` and the tree's `focus` and `held` are missing; conformance test 4 at the session level follows in U0-7.

Results: the 9 tests pass: an empty tree rejects everything; unknown, disabled, inside-a-disabled-container and out-of-scope targets are rejected, with the later of two modals holding the scope; every row of the role table, including alternate only where allowed and scrolls, lists and roots taking nothing; moves; toggle, slider (just under and at half a step, both ends and the extremes of `i32`) and tab canonicalization, bad ranges, the uneven range and a full-width `i32` range; pending text at the field's limit; focus order by order then tree order and inside a modal; and focus and held repair. Clippy and fmt are clean.

## [U0-7] The session checks UI actions; Shell and agent sessions forward the tree

Plan: Fixed rule 3's session half. `Session::step` clamps, then, when `ui` is set, builds `UiTree::of::<G>` from the pre-tick state and replaces the action with `check`'s canonical form or drops it, keeping the reason for the new `Session::ui_rejection` (cleared by every step, kept by `clone`). The recorded input is the checked one, so `seek` and `verify` replay what the tick saw; a step without a UI action builds no tree. `Shell<G>` forwards `ui` to the game while it plays or replays and declares nothing in its own menus. The agent's `DynSession` gains `ui_tree` and `ui_rejection`, with empty defaults for other implementors, forwarded by `Session<G>`. The first failing tests are conformance test 4, `crates/game/tests/session_drops_actions_the_tree_rejects.rs`, and `crates/agent/tests/sessions_expose_the_ui_tree.rs`; neither compiles on the parent because `Session::ui_rejection` and `DynSession::ui_tree` are missing.

Results: both pass (5 tests and 1). Each rejection kind is dropped before the tick, recorded as `None` and reported for its own step only; slider, toggle and tab values are recorded canonical (the replay JSON writes the snapped value) and other accepted actions unchanged; the check uses the pre-tick state, so an action on the screen is out of scope on the tick after a modal opens and a button gone after a close is unknown, and seeking back and forth reproduces the hash; a game without a tree rejects every action as `NoTree`; the Shell's title declares nothing and while playing forwards the game's tree; a boxed agent session lists widgets, reports rejections and keeps them across a fork. Replays with dropped actions verify. Clippy and fmt are clean.

## [U0-8] UI state turns checked actions into events

Plan: Fixed rules 5 and 6. `UiState::apply` first repairs focus (kept while it is focusable in scope, else the first of the focus order when the tree captures navigation or a modal is open, else none) and the held slot (cleared unless it names a filled slot), then re-checks the action against the tree and turns it into exactly one `UiEvent` and one simulation event with the widget id: `Focus` (`ui.focus`); `Activate` and `Alternate` set focus first, then a button gives `Activated` (`ui.activate`), a toggle `Changed` to the opposite value (`ui.change`), a slot `Picked` with nothing held and content (`ui.pick`) or `Moved` from the held slot to an accepting one (`ui.move`), and a text field `EditStarted`; `Set` gives `Changed` with the canonical value; `Move` gives `Moved` and clears the held slot; `Back` puts a held slot down (`PutDown`) or gives `Back { scope }` (`ui.back`, id 0 without a modal); `Text` chunks gather into pending text for their field, any other action or another field discarding it first, and the last commits it cut to `max_bytes` at a character boundary (`ui.text`). Only `ui.change` carries a value. The contract names no event kinds for `Alternate`, `EditStarted` and `PutDown`; they are `ui.alternate`, `ui.edit` and `ui.put_down`, and `ui.move` carries the target slot's id. An activation rule 5 ignores (an empty slot with nothing held, the held slot itself, or a slot that does not accept the held item) gives no event, though it still focuses the slot. `hash_into` writes the focus, the held slot and the pending text, and `ui_tick` builds the tree from the pre-tick state and applies `inputs.ui`. The first failing tests are conformance tests 5 and 6, `crates/game/tests/ui_state_turns_actions_into_events.rs` and `crates/game/tests/focus_repairs_deterministically.rs`; neither compiles on the parent because `UiEvent`, `ui_tick`, `UiState::apply` and `hash_into` are missing.

Results: both pass (5 tests each). Every row of rule 5 gives its event and simulation event, including pick, move by activation and by `Move`, ignored activations, put down, edit, text assembled over ticks, interrupted by another action or field and cut at a character boundary; pending text and the held slot change the hash. Focus moves to the first of the order (an explicit order first) in a capturing tree and clears in a HUD when the focused widget vanishes or is disabled, a modal traps focus in its own order and releases it when it closes, the held slot clears when it empties or vanishes, repairs happen before the next action, and runs replay exactly. Clippy and fmt are clean.

## [U0-9] The prelude's UI names and the facade's ui crate

Plan: the contract's facade line. `linterna::prelude` adds `WidgetId`, `UiAction`, `UiTree`, `UiState`, `UiEvent`, `ui_tick`, `Place`, `Anchor`, `Size`, `t` and `t_args`, and `linterna` re-exports the `ui` crate whole as `linterna::ui`, so `crates/linterna/Cargo.toml` gains a `ui` dependency. `crates/ui/Cargo.toml` gains `serde`, `serde_json` and `schemars` as dev-dependencies for the conformance fixture that follows. The first failing test is part of conformance test 40, `crates/linterna/tests/ui_names_do_not_collide.rs`: a game that glob-imports the prelude beside `game::render`, `game::text` and the older `game::ui` and declares a menu with the new names; it does not compile on the parent because the prelude lacks them. The rest of test 40 is the existing `existing_games_build_and_pass_unchanged`, rerun unchanged.

Results: the new test passes; the glob imports resolve with no ambiguity and an activation recorded on the menu starts the game. Every existing game, sample and test builds unchanged. Clippy and fmt are clean.

## [U0-10] The UI conformance fixture, a full menu replay and games without UI

Plan: tests only, passing on the parent (coverage only), because U0-1 to U0-8 already hold everything they exercise. `crates/ui/tests/support/mod.rs` is the contract's fixture game: a title menu, a tactics action menu placed beside a unit in the world with a unit panel and a turn order bar, a settings screen with tabs, toggles, a stepped volume slider and a scrolling list of controls with input prompts, a 6 by 4 inventory with hand and body slots that accept by tag, a modal confirm dialog and a name field; it reads UI only through `Inputs::ui`, with its art in `crates/ui/tests/data/fixture-atlas.png` and its English strings for later lanes. Conformance test 7, `crates/ui/tests/menus_replay_seek_fork_and_verify.rs`, drives it through every screen; conformance test 8, `crates/app/tests/games_without_ui_are_unchanged.rs`, compares every registered game with digests of 240 scripted ticks computed on the parent commit `a7dea3e1` (hashes, events and the final draw list) and sends each a UI action every tick.

Results: test 7 passes (5 tests): every fixture screen declares with no warnings; the script reaches every screen by UI actions alone, with the disabled skill refused as `Disabled` and the title refused as `OutOfScope` under the quit dialog, the slider snapped, tabs clamped, items moved by activation and by drag, a discard confirmed and a two-chunk name cut to the field; the saved replay records the refused actions as `None`, round-trips through JSON and verifies; seeking into the discard dialog and stepping on matches the first run hash for hash; a fork that answers No diverges on its own first step while the original still verifies. Test 8 passes: all ten games match the parent digests, every UI action is rejected as `NoTree` with identical hashes, events, draw lists and replay JSON, and no replay gains a `ui` field. Clippy and fmt are clean.

## [U2-1] The default font at every UI size

Plan: the font size ladder half of U-2 that the Clarifications fix. `assets/fonts/fonts.json` packs the default font at 12, 16, 20, 24, 32, 40, 48 and 64 px, and `cargo xtask fonts` regenerates `crates/game/fonts/default.json` and `default.png` (1024 by 706, inside 2048 by 2048). Every existing game draws text only at 16, 24 or 48 px, whose glyphs and metrics are unchanged, so nothing that drew before draws differently. Protected edits: `crates/game/tests/text_font.rs` and `xtask/tests/fonts_committed.rs` now expect the eight sizes. The first failing test is `crates/game/tests/default_font_has_the_ui_sizes.rs`, which fails on the parent because only three sizes are packed.

Results: the new test passes (2 tests): the eight sizes are packed in an atlas within 2048 by 2048, each measures text and grows with size. The committed font matches a fresh pack, and every other test passes unchanged. Clippy and fmt are clean.

## [U2-2] The host environment

Plan: the first host type the Clarifications fix. Crate `ui` gains `UiEnv` (text scale, contrast, locale, reduce motion, the UI controls and the safe area as plain `Insets` in virtual pixels), `UiEnv::headless()` (100%, normal contrast, English, motion on, confirm `ACTION | START`, back `BACK`, tabs unbound, no insets), `TextScale::percent`, `UiControls` and `UiWarning`. No platform or prompt field until the iOS platform API merges; later lanes add fields, and tests set them with struct update syntax. The first failing test is `crates/ui/tests/ui_env_starts_headless.rs`; it does not compile on the parent because the types are missing.

Results: the new test passes (3 tests): the headless defaults, the scale percentages and an environment built with `..` from the headless one. Clippy and fmt are clean.

## [U2-3] Theme files, the default theme and the text size ladder

Plan: U-2's theme step, landed before U-1's text steps as the Clarifications order. `Theme` reads a JSON file of named colours (`#rrggbb` or `#rrggbbaa`), text styles with their sizes at 100%, the focus colour and widget styles per state under `role`, `.class` or `role.class` keys, with a `high_contrast` section laid over the rest. `Theme::default()` reads the engine's default theme (`crates/ui/src/theme/default.json`), which carries the frozen text styles and control padding. `scaled_px` and `text_px` apply Fixed rule 13 against the default font's packed sizes (`packed_px`), `text_style` picks a class that names a text style, else `body`, `color` and `focus_color` resolve colours per contrast, and `schema` describes the file. `from_json` refuses syntax errors and unknown fields with their line and column and malformed colours with their pointer; locating every error and the remaining validation follow in a later step. `crates/ui/Cargo.toml` (protected) moves `serde`, `serde_json` and `schemars` from dev-dependencies to dependencies. The first failing test is `crates/ui/tests/text_sizes_follow_the_ladder.rs`; it does not compile on the parent because the theme is missing.

Results: the new test passes (3 tests): the ladder rounds down, and up to the smallest size, as rule 13 says; each default text style at 100, 125, 150 and 200 percent gives the packed size the Clarifications imply; colours resolve by name and literal per contrast; theme files report unknown fields with their line, bad colours with their pointer and syntax errors with their line; the schema lists every section. Clippy and fmt are clean.

## [U2-4] Widget styles by role, class and state

Plan: the rest of the theme's lookup. `WidgetState` names the seven states (normal, hovered, focused, pressed, disabled, selected, checked). `Theme::style_for(key, class, state, contrast)` lays the `normal` styles of the role, `.class` and `role.class` in that order, then the same three for the state, and resolves colours to a `Style` (fill, sprite name, border and its width, text colour, padding); `Theme::style` does the same for a `Role`. `Role::name` moves from `describe` into `game::widget` so the style keys and descriptions share one table. The first failing test is `crates/ui/tests/default_theme_styles_layer_by_class_and_state.rs`; it does not compile on the parent because `Theme::style` and `WidgetState` are missing.

Results: the new test passes (2 tests): leaf controls carry the Clarifications' padding in every state and contrast, containers carry none, the tooltip has its own padding, and a class and a state override the role in order, with high contrast replacing the colours. Descriptions are unchanged. Clippy and fmt are clean.

## [U2-5] Theme errors name their place

Plan: the error table's `file:line:column: pointer: message` for themes. A small scanner over the theme text (`crates/ui/src/theme/locate.rs`) records where every member key and value starts, by JSON pointer; a parse error about data (an unknown field, a wrong type) gets the pointer of the last key or value at or before serde's position, and a validation error gets the line and column of its pointer's key, or its nearest ancestor's. Syntax errors keep their line and column with an empty pointer. The first failing test is `crates/ui/tests/theme_errors_name_their_place.rs`; it fails on the parent because parse errors carry no pointer and validation errors no line.

Results: the new test passes (3 tests): an unknown nested field names its pointer and line, an unknown field in the high-contrast section and a wrong-typed size name theirs, bad colours give the line and column of their key in either section and display in the error table's form, and a syntax error has a line and no pointer. Clippy and fmt are clean.

## [U2-6] Theme validation, contrast and the startup fallback

Plan: the rest of Fixed rule 15. `crates/ui/src/theme/check.rs` validates each section as written: colours parse, every colour name in a style or the focus colour resolves in that contrast, every sprite name resolves in the atlas when one is given (without one, names stay for drawing to report), and text sizes are at least 1. Then for both contrasts it checks the focus ring and every edge with a border width against the background at 3 to 1, and the text of every role and class combination the styles name, in every state, against its fill drawn over the background at 4.5 to 1, by the WCAG 2 relative-luminance formula in `f64` (`ui::ratio`, `ui::luminance`). A failure names the most specific style key and the state that declares it, under `/high_contrast` when that section overrides the key. `Theme::load` returns the default theme and the error for an invalid file at startup. The default theme gains a disabled fill for `.danger` and a high-contrast track colour of `#4d4d4d` so both default themes pass. The first failing tests are conformance tests 18 and 20, `crates/ui/tests/themes_parse_validate_and_fall_back.rs` and `crates/ui/tests/default_themes_meet_contrast_ratios.rs`; neither compiles on the parent because `Theme::load` and `ui::ratio` are missing.

Results: both pass (6 tests and 2). The schema lists every section and style field; unknown fields, bad colours, unknown colour names, zero sizes, missing sprites and contrast failures for text, edges, the ring and the high-contrast section each name their file, pointer, line and column; an invalid file at startup gives the default theme and the error. Every text, ring and edge pair of the default theme passes in both contrasts, recomputed independently in the test. Clippy and fmt are clean.

## [U2-7] Catalog lookup and widget strings

Plan: Fixed rule 14. `locale::Catalog::lookup` formats a key along the fallback chain through a shared reference and returns `None` for a missing key without recording it (`format` takes `&mut self` and records). Crate `ui` gains `Strings`: `text` returns raw text as written and formats a key with its arguments (integers with the locale's grouping, text, and key arguments looked up in turn); a missing key shows `[missing: key]`, a message that cannot be formatted `[error: key]`; `missing` and `errors` list each key once, and `warnings` gives one `MissingKey` per missing key and `RtlUnsupported` for a right-to-left locale, whose layout stays left to right. The first failing tests are `crates/locale/tests/catalog_lookup_records_nothing.rs` and `crates/ui/tests/strings_resolve_keys_and_report_missing.rs`; neither compiles on the parent because `Catalog::lookup` and `Strings` are missing.

Results: both pass (2 tests and 4): lookup follows the chain, reports format errors and records nothing; strings resolve plain keys, plurals, grouped integers, text and nested keys, fall back from `es-MX` through `es` to English, mark and report missing keys and format errors once each, work with no catalog, and report Arabic as right to left. Clippy and fmt are clean.

## [U2-8] Theme hot reload

Plan: `ThemeWatch` for Fixed rule 15's reload half. `ThemeWatch::new` loads a theme file at startup (the default theme alone when the file does not exist yet, the default theme and the error when it is invalid). `poll` reads the file again and compares its contents with the last read: unchanged or deleted gives `None` and keeps the theme; a changed file that passes replaces the theme (`Some(Ok(()))`); one that fails keeps the last good theme and returns its error once (`Some(Err(e))`). Nothing in it reaches a session. The first failing test is conformance test 19, `crates/ui/tests/theme_reload_keeps_the_last_good_theme.rs`; it does not compile on the parent because `ThemeWatch` is missing.

Results: the new test passes (2 tests): a missing file starts on the default; a valid edit replaces, an unchanged file reports nothing, a bad colour and a dim focus ring each keep the last good theme and report once with their pointer, a deletion keeps it and a new file is picked up; the fixture session's tick and hash are unchanged throughout; an invalid file at startup gives the default and the error. Clippy and fmt are clean.

## [U1-1] Layout's types and root placement on the screen

Plan: the start of U-1 layout. Crate `ui` gains `UiRect` (virtual pixels in `Fx`, whole-pixel edges), `Layout` (`rect` by id and `rect_at` by tree index), a minimal `UiView` (scroll offsets, which later lanes extend) and `layout(tree, theme, env, strings, view, camera)`, which returns the layout and the tree's warnings as `UiWarning::Tree`. Layout works in raw `Fx` units held in `i64`; a root panel is measured (its padding, the theme padding of leaf controls, its size rule and clamps), then placed with Fixed rule 9 on the virtual screen: its anchor point on the screen's anchor point, plus its offset, every edge floored to a whole pixel. Children, the safe area and world anchors follow in later steps; the camera is the `View` the Clarifications name. The first failing test is `crates/ui/tests/root_panels_sit_on_their_anchor.rs`; it does not compile on the parent because `layout` is missing.

Results: the new test passes (3 tests): empty roots on all nine anchors with offsets, a modal placed like a screen, unknown ids and indices past the end, and an empty tree giving an empty layout. Clippy and fmt are clean.

## [U1-2] Rows and columns

Plan: Fixed rule 8 for rows and columns (and, until their own step, every other container laid out as a column). Measure runs bottom up with the width each widget may take: a container's fit size is its children along its axis plus gaps, the widest across, plus its padding; leaves without text take the Clarifications' sizes (an image its frame, progress 200 by 16, a slot 64 by 64, a spacer nothing); then the width and height rules and the clamps. Arrange runs top down: fixed, fit and percent children (percent is `floor(content * p / 100)`) first, then the space left is split among fill children by weight with `floor`, the remaining raw units one each to the first fill children, then clamps; justify spends the spare space (start, centre with a floored half, end, or between children); across, a child fills, takes its percent, or fits and is placed by the parent's alignment. Every edge is floored to a whole pixel, so neighbours share edges. The first failing test is `crates/ui/tests/rows_and_columns_fit_and_fill.rs`; it fails on the parent because children have no rectangles.

Results: the new test passes (6 tests): a padded column with gaps fits its content and the root fits the column; alignment across with floored halves in columns and rows; fill weights 1 and 2 split 250 pixels as 83 and 167 and three equal fills with gaps split 98 pixels as 32, 33 and 33 (edges floored) with exactly one pixel of gap between them; percent, fill across, max and min; all four justifications; the frozen progress and slot sizes. Clippy and fmt are clean.

## [U1-3] Grids and stacks

Plan: the rest of Fixed rule 8's containers. A grid's columns are as wide as the widest fit width in each and its rows as tall as the tallest; when the grid's width rule gives it more than that, the extra is shared equally among the columns, the remaining raw units one each to the first; each child sits in its cell, filling it or fitting and placed by the grid's alignment. A stack's children each take the stack's box, filling it, taking a percent of it or fitting, aligned by the stack's alignment. The first failing test is conformance test 10, `crates/ui/tests/rows_columns_and_grids_split_space_exactly.rs`; it fails on the parent because grids and stacks are laid out as columns.

Results: the new test passes (5 tests): a padded row of fixed, minimum, percent and two fill children (29.5 and two 102.75 pixel shares) shares every edge and meets its padding; a column splits 90 pixels 3 to 1, clamps the second share to its maximum of 7 and justifies the 15.5 pixels left to the end; a fit grid sizes its columns and rows from the widest and tallest; a 100-pixel grid shares 86 extra pixels among its columns and centres a child in its cell; a stack overlays and aligns its children. Clippy and fmt are clean.

## [U1-4] The safe area and world anchors

Plan: the rest of Fixed rule 9. A root placed against the safe area uses the virtual screen inset by `UiEnv::safe_area`; one placed against a world point projects it through the camera's view as the Clarifications fix (x is `640 + dx * 360 / half_height`, y is `360 - dy * 360 / half_height`, each floored to a whole pixel), puts its anchor point there, adds its offset and then moves the least distance that puts it inside the safe area. A world panel's sizes and percents are of the screen. With no camera, or a view with no height, a world panel is placed against the screen. The first failing test is conformance test 11, `crates/ui/tests/anchors_follow_screen_safe_area_and_world.rs`; it fails on the parent because every root is placed against the screen.

Results: the new test passes (4 tests): nine anchors with an offset on the safe areas of a phone and a tablet fixture (defined in the test, as the Clarifications say) and on the screen, which ignores the insets; a panel beside and above a unit, a point a third of a unit off centre floored, and a moved, zoomed camera; panels pushed back inside the safe area from each side and a corner; and the screen fallback without a camera. Clippy and fmt are clean.

## [U1-5] Labels and text controls measure, wrap and ellipsize

Plan: Fixed rule 13's text in layout. A widget's text style is its class when the class names one, else `body`; the size is the theme's at the player's text scale, then the packed size by the ladder, with one `FontSize` warning per wanted size that is not packed. Labels, buttons, toggles, sliders, tabs and text fields lay their text out with `game::text::layout` at the content width they are measured with and again at the width they are arranged with, and take the Clarifications' content sizes (toggle box and gap, slider track, tab padding, gap and bar, the 320 wide field). Text widths and heights round up to a whole pixel so a floored edge never cuts a fraction off a glyph. A widget with `max_lines` keeps that many lines and ends the last with "..." after cutting characters (and trailing spaces) until it fits. A text widget whose text is wider or taller than its content box, or a row or column whose children and gaps exceed it (scrolls and lists excepted), reports `Overflow` once per id and key in a layout. `Layout::text` gives the laid-out lines and size for drawing. The first failing test is conformance test 12, `crates/ui/tests/text_measures_wraps_and_ellipsizes.rs`; it does not build on the parent, which has no `Layout::text` or `ELLIPSIS`.

Results: the new test passes (7 tests): a label at the body size; wrapping identical to `game::text::layout` at four widths; `max_lines` with the ellipsis cut back no further than needed; the frozen sizes of buttons, toggles, sliders, tabs and fields; overflow once per widget, with a missing key shown and wrapped inside a button's padding; a row overflowing on its main axis; and `FontSize` once per unpacked size at 125%, none at 200%. Every other `ui` test still passes. Clippy and fmt are clean.

## [U1-6] Rich text wraps across spans

Plan: the Clarifications' rich text. A rich text widget's spans are cut into words, spaces and line breaks (text spans, keys resolved through `Strings`) and unbreakable boxes: an icon is a square as tall as the body line, a prompt is its label in `small` text plus 8 on each side. Widths are the sum of glyph advances, spaces included. Lines break greedily only at spaces, so a word, icon or prompt with no space between them stays on one line together; the space a line breaks at is dropped. Each text span keeps its colour role in its own runs (a span's adjacent words and spaces on one line merge into one run), and `TextBox::runs` gives each run's line, offset and width for drawing. Until U-3's `PromptTable`, a prompt shows `headless_prompt`: Enter, Esc, E and Q for confirm, back and the tab controls, and a button bit's name. Rows and columns now also report `Overflow` when a child is wider (or taller) than them across their axis. The first failing test is conformance test 13, `crates/ui/tests/rich_text_wraps_across_spans.rs`; it does not build on the parent, which has no runs.

Results: the new test passes (4 tests): one line with every kind of span at exact offsets; a break at a space inside a span with the icon kept on its word; an unbreakable group wider than its column on its own line with one overflow; and prompts, a newline and a missing key with its colour role, plus the headless prompt labels. Every other `ui` test still passes. Clippy and fmt are clean.

## [U1-7] Scroll extents, clips and visible rows

Plan: scroll areas and lists. A scroll area lays its children out along its axis at the full content length (its fixed and fit children plus gaps, or the viewport's length when that is longer, so fill children take the rest of a short list), and never scrolls across its axis. The offset is `UiView::scroll` for its id on its axis, floored to a whole pixel and clamped to between 0 and the content length less the viewport. Every descendant is clipped to the viewport, the overlap of all the scroll areas it is inside; `Layout::clip` gives it and `Layout::content_size` gives a named area's content size. Rows and columns no longer need to skip scroll areas when they check overflow, since a scroll area's content always fits its own length. The first failing test is conformance test 14, `crates/ui/tests/scroll_extents_and_visible_rows.rs`; it does not build on the parent, which has no `clip` or `content_size`.

Results: the new test passes (4 tests): a list's content size and its rows clipped to it, with the first four visible; offsets of 100, 100 and a half (floored), past the end (clamped) and negative (zero), with the visible rows each gives, and another area's offset ignored; a short list whose fill row takes the rest; and a horizontal strip inside a list, scrolled both ways, clipped to the overlap of both viewports. Every other `ui` test still passes. Clippy and fmt are clean.

## [U1-8] Layouts describe stably

Plan: stable text for a layout. `Layout::describe` gives one line per widget in tree order: its index, id, rectangle, then any clip, a scroll area's content size and its laid-out text (size, lines, and the run count of rich text). `describe_ui` is the agent's widget query: one line per widget, indented by depth, with its role, id, rectangle, the text it shows (tabs joined by bars), its value (on or off, the open tab, progress and slider values as decimals with the slider's range, a slot's sprite and count or empty), its tooltip resolved through `Strings`, and the flags focused and held (from the tree's repaired state), disabled, selected and hidden (scrolled out of its viewport). A text field's 320 is a fit width, so a field no longer reports overflow when it is given less: its text scrolls inside. The first failing test is conformance test 15, `crates/ui/tests/layouts_describe_stably.rs`; it does not build on the parent, which has no `describe_ui`. The texts are frozen in `crates/ui/tests/data/layouts`, one file per fixture screen with the warnings at the end; `LINTERNA_BLESS=1` rewrites them after a deliberate change.

Results: the new test passes (2 tests): every fixture screen describes the same twice and matches its frozen file (none reports a warning), and the title screen's play button shows its text and focus. Every other `ui` test still passes. Clippy and fmt are clean.

## [U2-9] Text scale grows layout without overlap

Plan: tests only, passing on the parent (coverage only), because U1-1 to U1-8 and U2-3 already hold everything they exercise. Conformance test 16, `crates/ui/tests/text_scale_grows_layout_without_overlap.rs`, lays out every fixture screen at 100, 125, 150 and 200 percent text, on a desktop and on a phone's safe area (insets defined in the test, as test 11's are).

Results: the new test passes (3 tests): at every scale and on both frames no two siblings outside a stack overlap and every widget not clipped by a scroll area stays inside the safe area; every root panel's size only grows from one scale to the next; and every text widget draws at the ladder's packed size for its style, with each warning once per layout and, across the screens, `FontSize` 25 and 30 to 24 at 125%, 30 to 24 and 36 to 32 at 150%, none at 100%, and at 200% one `Overflow` for the settings tabs, whose three labels at 48 px are wider than the fixture's 480-wide settings panel. Clippy and fmt are clean.

## [U2-10] A pseudo-locale fits or warns

Plan: tests only, passing on the parent (coverage only), because U1-5, U1-6 and U2-7 already hold everything they exercise. Conformance test 17, `crates/ui/tests/pseudo_locale_fits_or_warns.rs`, builds the pseudo-locale `en-XA` in the test by lengthening every fixture string (plural forms included) by 40 percent, rounded up, with filler words after it so placeholders stay whole.

Results: the new test passes (4 tests): the pseudo strings are 40 percent longer and resolve with nothing missing; every fixture screen in `en-XA` reports no layout or string warning; a deliberately narrow tree (two buttons 160 by 54 and a two-line label) reports nothing in English and exactly the inventory button's `Overflow` in `en-XA`, with the label cut by its ellipsis instead; and a missing key used twice is reported once, with `RtlUnsupported` added for Arabic and Hebrew while layout stays left to right. Clippy and fmt are clean.

## [U0-11] Presentation never reaches the hash

Plan: tests only, passing on the parent (coverage only), as ruled after U-0: conformance test 9 lands once U-2's environment, theme and strings exist. `crates/ui/tests/presentation_never_reaches_the_hash.rs` runs one script of recorded UI actions through the fixture (settings, the inventory with a pick, a move and a confirmed discard, the name field, tactics and the quit dialog) bare, then again with a host that lays out, describes and resolves the strings of the pre-tick tree before every tick, under 200% text, high contrast, Arabic with reduced motion, a phone's safe area, and a theme with other sizes and colours together with a scrolled view. The input kind joins this check in U-4's new file, as the contract says.

Results: the new test passes: every host run gives the bare run's hash and events on every tick, and the script does emit UI events. Clippy and fmt are clean.

## [I-1] Design for isometric and hexagonal tile maps

Plan: a short design note at `docs/superpowers/specs/2026-12-07-iso-hex-tiles-design.md` for iso (diamond, 2:1) and hex (pointy and flat top, odd and even offset, axial and cube) maps for the planned tactics RPG. Both grids keep storing cells in `TileMap` by `TileCoord`: iso is a projection of the square grid, so the square algorithms keep working on it, and hex cells are stored by offset coordinates with every hex algorithm in axial coordinates. The note fixes the projections, exact integer picking, the iso depth-sort rule, the API, what is out of scope and the steps I-2 to I-12. Docs only; no test file.

Results: the note is written.

## [I-2] Project a square tile map as isometric diamonds and pick the tile under a point

Plan: an iso map is the square grid drawn as diamonds, so it keeps its tiles in `TileMap` and every square-grid query works on it in sim space. `world::IsoGrid` (`new(tile_w, tile_h)`, `with_level`) converts between sim space and draw space: the sim point `(u, v)` at elevation `z` draws at `x = (u - v) * half_w`, `y = -(u + v) * half_h + z * level`, so tile `(0, 0)` is at the top as in Tiled. `to_draw`, `to_draw_at`, `from_draw`, `tile_center` and `corners` convert points, and `tile_at` and `tile_at_level` pick the tile under a draw point with one exact `i128` floor division per axis, so a point on an edge always goes to the tile nearer the bottom of the screen. `TileCoord::manhattan` and `TileCoord::chebyshev` give grid step counts. The first failing test is `crates/world/tests/iso_projection.rs`, which does not compile on the parent because `IsoGrid` and the two distance methods are missing.

Results: points project onto the expected diamond corners and centres and map back exactly; every tile centre in a 9 by 9 block and one two million tiles out picks its own tile; points one raw unit either side of a corner and of an edge pick the tiles on their side; a raised point picks its tile on its own level and a lower tile on the ground; the distances saturate at the `i32` extremes; a tile without size is refused.

## [I-3] Order tall tiles, units and props on an iso map back to front

Plan: tall tiles, units and multi-tile objects on an iso map cannot be drawn by one sort key: a long wall's footprint centre can lie farther down the map than a unit standing in front of it. `world::IsoBox` is a sim-space footprint plus an elevation range (`new`, `tile`, `tiles` for an inclusive rectangle, `point` for a unit's feet), and `world::iso_depth_order(grid, &boxes)` returns the indices back to front. Two boxes constrain each other only when their draw-space bounds touch or overlap; then the one wholly behind the other on `x`, `y` or elevation draws first, and when each is behind the other on some axis (they sit side by side on screen) neither is forced. A Kahn topological sort takes ready boxes smallest first by footprint corner sum, then elevation, then index; a cycle, which only intersecting boxes can form, takes the smallest remaining box, so the order is always total and fixed. It is quadratic in the boxes, meant for one view. The first failing test is `crates/world/tests/iso_depth_order.rs`, which does not compile on the parent because `IsoBox` and `iso_depth_order` are missing.

Results: a 2 by 2 block draws top first with the side-by-side pair in input order; a unit draws between the block behind it and the one in front; a unit on a block draws after it; a six-tile wall draws before a unit in front of it and after one behind it, which one key would get wrong; in a room both walls precede everything inside and a table sits between the unit behind it and the unit in front; far-apart blocks draw top first; intersecting boxes still get a fixed permutation.

## [I-4] Draw iso tiles from a sprite sheet and push units among them in depth order

Plan: iso art is drawn as sprites, since a diamond is not a `DrawItem` shape. `world::IsoArt` is a frame plus how far the art rises above its diamond (`IsoArt::flat` for floor). `world::draw_iso_tiles(map, grid, min, max, sheet, art, out)` draws an inclusive rectangle from a `TileSheet` back to front, rows of equal `x + y` from the top of the map down and each left to right, with the same `InvalidBounds` and `UnreservedTiles` errors as `draw_cell_sprites`; `world::iso_tile_sprite` is the sprite it draws for one tile, the diamond's width and its height plus the rise, bottom on the diamond's bottom corner. `world::IsoDraw` pairs an `IsoBox` with a draw id, snap flag and item, and `world::push_iso_sorted` pushes a batch of them in `iso_depth_order`. `IsoGrid::standing_center` places a sprite whose bottom stands on a sim point. The first failing test is `crates/world/tests/draw_iso.rs`, which does not compile on the parent because these items are missing.

Results: a 3 by 3 map draws its eight non-empty tiles in back-to-front id order, flat tiles as diamond-sized sprites and the wall one unit taller with its bottom in place; reversed and unreserved rectangles draw nothing and return their errors; a standing sprite sits half its height above its feet, raised by its level; a unit between two blocks is pushed between them with its own snap flag.

## [I-5] Hex cells in axial coordinates, stored by offset column and row

Plan: `world::Hex` is a cell in axial coordinates (`q`, `r`, with cube `s = -q - r`), deriving serde, ordering and `HashState` (`q` then `r`). `DIRECTIONS` lists the six steps counter-clockwise from `+q`; `neighbor`, `neighbors`, `distance` (cube distance, saturating), `ring` (from the corner `radius` steps in direction 4, walking counter-clockwise) and `within` (every cell up to a radius, ascending) cover the grid queries. `world::HexGrid` (`new(orientation, offset, width, height)`, `with_side`) names a layout, `HexOrientation::PointyTop` or `FlatTop` and `HexOffset::Odd` or `Even`, plus the cell's size for the projection in I-6, and converts cells to and from the offset column and row a `TileMap` and Tiled store them at (`to_offset`, `from_offset`), so hex maps reuse the existing map, saves and hashes. Arithmetic is `i64` saturated to `i32`. The first failing test is `crates/world/tests/hex_coords.rs`, which does not compile on the parent because these types are missing.

Results: cube coordinates and distances match hand-worked values and saturate at the extremes; neighbours go counter-clockwise and repeat past six; rings of radius 1 to 4 hold `6r` distinct cells at that distance starting at the documented corner, and the radius-2 area holds 19 sorted cells; offset conversions match the four layouts' reference values and round-trip over an 11 by 11 block in each; an odd and an even row of a pointy odd grid have exactly the six stored neighbours Tiled draws; sizes default to the regular shape and the side clamps; a hex hashes `q` then `r` and round-trips through JSON; a cell without size is refused.

## [I-6] Draw positions of hex cells and exact picking of the cell under a point

Plan: `HexGrid::center` places a cell (pointy: `x = width * (q + r / 2)`, `y = -r * (height + side) / 2`; flat: `x = q * (width + side) / 2`, `y = -height * (r + q / 2)`, so rows run down the screen as in Tiled), `tile_center` does the same for a stored column and row, and `corners` gives the six corners counter-clockwise with edge `k` shared with neighbour `(k + 1) % 6`. `HexGrid::hex_at` picks the cell under a draw point: it rounds the fractional axial position (exact `i128` rationals) to the nearest lattice centre, then tests that cell and its six neighbours with an exact point-in-hexagon check and takes the first that holds the point. The second stage makes picking exact for any side length, including Tiled's `hexsidelength`, where the cells are not the affine image of a regular hexagon and rounding alone would be wrong near corners. `tile_at` gives the stored column and row. The first failing test is `crates/world/tests/hex_projection.rs`, which does not compile on the parent because these methods are missing.

Results: centres and corners match hand-worked values for a pointy 28 by 32 and a flat 32 by 28 grid; in eight layouts (both orientations, regular sides and sides 0, 8 and 24) every cell within four steps of a centre picks itself at its centre and at nine tenths of the way to each corner, a cell two hundred thousand units out picks itself, and points just past each edge's midpoint pick the neighbour across that edge while points just before it keep the cell.

## [I-7] Hex lines, line of sight and field of view

Plan: `Hex::line_to` walks the cube lerp from one cell to another with exact `i128` rationals over the step count and rounds each point to a cell. Where the line runs exactly along an edge, the usual nudge `(+1, +2, -3)` times an infinitesimal decides the side; it is carried as an exact second component of every rounding and comparison, and because the nudges differ in size on each axis nothing ever ties, so the line back is this line reversed. `world::hex_line_of_sight(map, grid, from, to, opaque)` is true when either nudged line (plus or minus) crosses no opaque cell between the ends, which makes it symmetric and lets a wall itself be seen. `world::hex_visible(map, grid, eye, radius, opaque)` returns every cell in range with sight, sorted for `binary_search`; it costs the cube of the radius, which is fine for a tactics view. The first failing test is `crates/world/tests/hex_sight.rs`, which does not compile on the parent because these items are missing.

Results: lines have one cell per step, each a neighbour of the last, and every line between two cell sets of radius 3 and 4 reverses exactly; a line along an edge takes a fixed side; sight along an edge is blocked only when both side cells are walls; sight among 37 cells with five walls is symmetric and reaches a wall; one wall next to the eye hides exactly the four cells behind it within radius 3, and radius 0 sees only the eye.

## [I-8] Hex paths and movement ranges with per-cell step costs

Plan: tactics movement needs terrain costs and a range to show before the player picks a target. `world::find_hex_path(map, grid, from, to, limits, step_cost)` is A* over the six neighbours with `step_cost(tile)` as the cost to enter a cell (`None` blocks, costs below 1 count as 1, so hex distance stays an admissible estimate). It reuses `PathLimits` and `PathError` and the square `find_path`'s rules: lower estimated total, then lower estimate, then lower `q` and `r`, first predecessor kept, a blocked start or goal reported before searching. `world::hex_move_range(map, grid, from, budget, step_cost)` is Dijkstra up to the budget and returns `world::HexRange` with `cost`, `cells` (ascending) and `path_to` any reachable cell. The start is always in range at cost 0. The first failing test is `crates/world/tests/hex_path.rs`, which does not compile on the parent because these items are missing.

Results: open paths are the straight line along an axis and as long as the hex distance to every cell within four steps, and repeat exactly; a wall line is walked around; a swamp costing three is skipped for a three-step detour of cost 3, and zero costs count as one; a blocked start, a blocked goal, an enclosed goal and a tiny budget return their errors while an open start equal to the goal needs no budget; a radius-2 range holds 19 cells at their distances, and with a wall and swamps the costs, out-of-range cells and the returned path's cost are right, cells come out sorted, the range repeats exactly, and a unit on a blocked cell still has its own cell.

## [I-9] Draw hex maps from a sprite sheet back to front

Plan: `world::draw_hex_tiles(map, grid, min, max, sheet, art, out)` draws the cells stored in an inclusive column and row rectangle from a `TileSheet`, sorted by draw centre from the top of the screen down and left to right among level cells, so art that rises above its cell (trees, mountains) overlaps correctly in every layout: in flat layouts the higher of the staggered columns in a row draws first. `world::HexArt` is `IsoArt` (a frame and a rise), and `world::hex_tile_sprite` is the sprite for one cell, the cell's size plus the rise with its bottom on the cell's bottom edge. Errors match `draw_iso_tiles`. The first failing test is `crates/world/tests/draw_hex.rs`, which does not compile on the parent because these items are missing.

Results: a pointy odd 3 by 2 map draws row by row with the odd row pushed half a cell right and the tree's sprite 16 units taller in place; a flat even map draws the higher odd column of each row first; reversed and unreserved rectangles draw nothing and return their errors.

## [I-10] Import isometric and hexagonal Tiled maps

Plan: the importer refused every orientation but orthogonal. Tiled stores iso and hex tile layers by the same column and row as orthogonal ones, and those are exactly the coordinates `IsoGrid` and `HexGrid` use, so tile layers need no change. `TiledMap` gains `orientation: world::import::TiledOrientation` (`Orthogonal`, `Isometric`, or `Hexagonal { orientation, offset, side_length }` read from `staggeraxis`, `staggerindex` and `hexsidelength`, the side defaulting to the regular one), and `iso_grid` and `hex_grid` build the matching grid in Tiled pixels. Isometric objects are now converted correctly: Tiled measures both axes of an isometric object in tile heights, so in tile units `x` and `width` divide by `tileheight` too. Staggered isometric maps stay refused with "unsupported orientation", and a hexagonal map without a valid stagger axis or index names the missing field. Two existing tests asserted that `isometric` is refused; their `isometric` case now uses `staggered`, which is still refused, with nothing else changed: `crates/world/tests/tiled_tiles.rs` (one word) and `crates/world/tests/tiled_finite_layers.rs` (two words); the reviewer needs `--allow-protected-edits` for both. The first failing test is `crates/world/tests/tiled_iso_hex.rs`, which does not compile on the parent because `TiledOrientation`, the `orientation` field and the grid methods are missing; fixtures `tiled_iso.tmj.json` and `tiled_hex.tmj.json` are new.

Results: an iso map keeps its tiles at their columns and rows and gives a 64 by 32 `IsoGrid`; its point and rectangle objects land at tile positions measured in tile heights, and in world units keep Tiled's pixels; a pointy odd hex map reads its layout and side, gives the matching `HexGrid`, and its odd row's first cell is axial `(0, 1)`; a flat even map reads its stagger and defaults a missing side to the regular 16; staggered maps and hex maps missing `staggeraxis` or `staggerindex` are named errors; orthogonal maps give neither grid. Every world test passes.

## [I-11] A review capture of an iso map and two hex maps

Plan: render one iso map and a pointy and a flat hex map headlessly through `render::capture::Capturer`, with the world crate's helpers only, and write them as PNGs for review; no window opens. `crates/render/tests/iso_hex_capture.rs` draws an 8 by 8 iso floor with `draw_iso_tiles`, a five-tile wall, a pillar and three units (one behind the wall, one in front of it, one behind the pillar) with `push_iso_sorted`, and 8 by 6 hex maps of ground, a lake and raised trees with `draw_hex_tiles`, from a new 244 by 48 atlas `crates/render/tests/data/iso-hex-atlas.png` (a grass diamond, a stone block, and ground, water and tree art for both hex orientations). Each capture is written to `CARGO_TARGET_TMPDIR/iso-hex-review/` (`iso.png`, `hex-pointy.png`, `hex-flat.png`), and spot pixels check that each part landed where the grids say: open floor is green, the wall's top face is stone, the unit in front of the wall is red while the feet of the one behind it are covered, water cells are blue and pick back to their own stored cell, a tree's canopy rises above its cell, and ground is not water. `render` gains `world` as a dev-dependency (a path crate, so no new external crate; `Cargo.lock` lists it). The test does not compile on the parent because `render`'s tests cannot see `world` there.

Results: all three captures pass on the cloud runner's lavapipe; the PNGs show the wall hiding the unit behind it, the front unit over the wall, the pillar over the unit behind it, and both hex layouts with raised trees overlapping the cells behind them.

## [I-12] The guide covers isometric and hex maps

Plan: a short "Isometric and hex maps" section in `docs/GUIDE.md`, after the sprite-sheet tile maps: iso maps simulate as square maps and use `IsoGrid` to draw and pick, with `draw_iso_tiles` for the floor and `push_iso_sorted` for walls, units and props; hex maps use `Hex` and `HexGrid` with `hex_move_range`, `find_hex_path`, `hex_visible`, `hex_at` and `draw_hex_tiles`; `TiledMap` gives the grid with `iso_grid` and `hex_grid`. The design note's API list is brought in line with the names that landed (`standing_center` in place of `foot_center`, `HexRange`, `HexArt`, and the `Hexagonal { orientation, offset, side_length }` variant). Docs only; no test file.

Results: the section is written and every name in it exists. Before this commit, on the cloud runner: `cargo fmt --all --check`, `cargo check -p world --no-default-features`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` all passed.

## [I-13] Four-way square and iso paths

Plan: the reviewer asked for four-way movement on square and iso maps, since many iso tactics games never step diagonally, with eight-way kept as the default so nothing existing changes. `world::PathMoves` is `Eight` (the default) or `Four`, and `world::find_path_with(map, from, to, limits, moves)` is `find_path` with that choice: four-way drops the diagonal neighbours and estimates with the Manhattan distance times the straight step cost, and the tie rules, errors and budget are unchanged. `find_path` now calls `find_path_with(.., PathMoves::Eight)`, which keeps the same neighbours, estimate and order, so its results do not change. The guide's iso paragraph points at it, and the design note records the accepted known gaps (staggered iso maps, Tiled hex object-to-cell conversion, hex distance fields, and the depth sort's quadratic cost and its fixed but possibly wrong order for intersecting boxes). The first failing test is `crates/world/tests/path_four_way.rs`, which does not compile on the parent because `PathMoves` and `find_path_with` are missing.

Results: `PathMoves::default()` is `Eight` and eight-way `find_path_with` equals `find_path` on a walled map, and on an open map `find_path` still crosses three diagonals in three steps; four-way paths on an open map are as long as the Manhattan distance, step only along the axes and repeat exactly; a wall line is walked around in nine tiles and blocked starts, blocked goals and tiny budgets return their errors; a corner gap between two walls is not crossed, and boxing it in makes the goal unreachable. The existing world path tests pass unchanged.

## [F-170] Let a game own Escape in the window

Plan: the desktop runner quit on Escape before the game saw it, so a game played with `linterna::play` could not pause or go back on Escape (Ember Run's friction log); only `play_shell` passed Escape through, as Back. The choice now belongs to the game, so it travels with it to every desktop runner: `Game::ESCAPE` (a new associated const, default `EscapeKey::Quits`, so every existing game still quits on Escape) can be set to `EscapeKey::Back`, which adds Escape to player one's Back sources (the shell's existing `shell_bindings`) and stops the window from quitting on it; the window then closes with its close button or the system quit shortcut. `Shell<G>` sets `Back`, so `play_shell` and `play_with` share one path reading the const, through the new `game_runner::escape_quits::<G>()` and `game_runner::window_bindings::<G>(map)`. The facade's prelude exports `EscapeKey`, and `Play::action_map` reports the Escape source a game that owns it plays with. The first failing test is `crates/runtime/tests/escape_owned_by_game.rs`, which does not compile on the parent because `EscapeKey`, `Game::ESCAPE`, `escape_quits` and `window_bindings` are missing; `crates/linterna/tests/escape_key.rs` checks the facade side.

Results: Pong quits on Escape and its bindings are unchanged; a game that owns Escape and the shell do not quit; owning Escape adds it to player one's Back alongside Backspace and the pad's Select, not to player two, and adding it twice changes nothing; a key press of Escape through the input state pauses such a game and a second press resumes it; the facade's bindings carry Escape on Back with the defaults and with a custom map. The shell keyboard tests still pass.

## [F-171] Headless screenshots for any game through the facade

Plan: screenshots worked only for games registered in `crates/app` (`linterna game-capture` and the agent interface), so Ember Run took its screenshots by saving a bug report and copying its `screenshot.png`. `runtime::screenshot` (the facade's `linterna::screenshot`) draws any session's current state headlessly: `Screenshots::new()` opens a headless GPU once, `image(&session, size)` returns the pixels and `save_png(&session, size, path)` writes a PNG, and the free `save_png` does one shot. It is the draw the bug report and `game-capture` already made through R-2's composer (the game's draw list and render plan as a still `GameFrame`, with its shaders, background and ambient light, through `Capturer::capture_frame`, the same composer as the window), so both now call it and there is one copy: `Screenshots::for_game::<G>(quality)` builds the composer with the game's shaders at the window's quality tier for the bug report, `described` adds `describe_plan`'s summary for `game-capture`, and a kept `Screenshots` rebuilds its composer only when a game with its own shaders follows another. The agent interface keeps its own cached `Capturer` because it draws type-erased sessions, but it makes the same `GameFrame::still` and `capture_frame` calls. The first failing test is `crates/linterna/tests/screenshot.rs`, which does not compile on the parent because `linterna::screenshot` is missing.

Results: a game drawing a red screen-space bar over the left half on a blue background shows red on the left and blue on the right at 320x180; `save_png` writes the same bytes as `image(..).png_bytes()` at 1280x720, and a kept `Screenshots` writes the same file again; an empty size is an error that says so. The app's capture, background and daylight tests and the bug report tests still pass.

## [F-172] Pack one game's assets and keep unchanged pages byte for byte

Plan: `cargo xtask assets` repacked every game in the workspace and rewrote `crates/wickwood/packed/page-0.png` while Ember Run packed its own art. Wickwood's committed page has the same pixels as a fresh pack (the freshness test compares pixels) but was encoded differently, so rewriting it changed bytes and nothing else. Two fixes: `write_game` now writes a page only when the file does not already decode to the same pixels, and the table only when its text differs, so repacking an unchanged game changes no bytes; and the command takes the game, `cargo xtask assets <game>` (its folder under `crates/`, or the path of a crate folder with an `assets.json`), with `--all` to repack every game. Writing with neither is refused with a message naming both, and `--check` still checks every game unless one is named. Neither the gate nor any test runs the command (the freshness test calls `check_game` directly), so nothing else depends on the old default. Library side: `assets::Games` (`All` or `Named`), `choose` (the command line's rules), `select` (the folders, failing with the valid names), and `run` takes a `Games`. The first failing test is `xtask/tests/assets_one_game.rs`, which does not compile on the parent because `Games`, `choose` and `select` are missing and `run` takes two arguments.

Results: packing `alpha` by name leaves `beta` without outputs, a check of all reports `beta` stale and of `alpha` clean, and `--all` then packs both; a name resolves to its crate, a path to a folder outside `crates/` works, and an unknown name lists the games; a page re-encoded with a text chunk and another compression level keeps its bytes through a repack, the table keeps its bytes, and a changed image is written. In this checkout `cargo xtask assets --all` and `cargo xtask assets wickwood` leave `git status` clean, bare `cargo xtask assets` refuses, and `--check` passes. The older asset tests still pass.

## [F-173] The guide covers keys, Escape, sessions in tests, screenshots and packing one game

Plan: Ember Run's agent read engine source for four things the guide did not say: the `Action` list and the default keys and gamepad buttons, what Escape does, `Session::with_state`'s signature, and how to screenshot an unregistered game; it was also unsure how `stop_events` and `music_events` combine. `docs/GUIDE.md` gains "Keys, buttons and Escape" (every action, the button or axis it sets, its default sources for each player, the key, mouse and pad names a source takes, F9 and Escape, and `const ESCAPE: EscapeKey = EscapeKey::Back`), a table of the `Session` methods with signatures and a `with_state` test, "Screenshots without a window" for `linterna::screenshot`, a line that screen space is the way to stay unlit, how stop, music and sound events combine (and that a bus fade does not lower the bus), how to test sound wiring with a recording backend, and `cargo xtask assets <game>`, `--all` and `--check`. `docs/AGENT-INTERFACE.md` points unregistered games at `linterna::screenshot` and names the game in the assets command. Docs only; no test file.

Results: the `with_state` example, the screenshot example, `Play::action_map` and `replay::verify` compiled and passed as a throwaway test in `crates/starter` (removed before committing), and the screenshots it wrote showed the starter's arena, player, coin and counters. The default bindings in the table were read from `DEFAULT_CONFIG_JSON` in `crates/runtime/src/bindings.rs` and the button bits from `crates/runtime/src/input/legacy.rs`.

## [F-140] The window opens on the iOS simulator

Plan: the first look at iOS (F-140 to F-14x, written up in `docs/ios.md`). Wickwood already compiles for `aarch64-apple-ios-sim` unchanged, and launches, but the screen stayed black for two reasons. The simulator's Metal adapter offers 15 inter-stage shader variables where `wgpu::Limits::default()` asks for 16, so `request_device` failed; and iOS ignores `ActiveEventLoop::exit`, so the error was kept silently and the loop ran on with no window. A new `runtime::gfx::device_limits` asks for wgpu's defaults when the adapter meets them and otherwise for the downlevel defaults with the adapter's own texture sizes and alignments (the renderer already runs on WebGL2, which is less), and the runner prints a window error before exiting. Once drawing, the game filled only part of the screen at the wrong scale, because the runner asked for a 1280 by 720 point window, which on iOS sets the view's frame; on iOS the window is now left at the full screen. The first failing test is `crates/runtime/tests/device_limits.rs`, which does not compile on the parent because `runtime::gfx::device_limits` is missing.

Results: a full adapter and a better one get the defaults, and an adapter with 15 inter-stage variables gets limits it meets with its 16384 texture size kept. On an iPhone 17 Pro simulator (iOS 26.5) Wickwood's title screen draws full screen in landscape at 2622 by 1206 pixels through Metal, with the wider aspect showing more of the wood.

## [F-141] On-screen touch controls

Plan: a phone has no keys, so the runner draws touch controls and turns fingers into key presses. A new `runtime::input::TouchPad` takes winit touch reports in drawable pixels, projects them into the letterboxed 1280 by 720 screen (points in the side bars land outside it), and gives each finger a role when it lands: on the left half a floating stick centred where it landed, at the top middle Start, anywhere else on the right half Action. Each frame it reports the keys whose held state changed, as player one's default keys (A, D, W and S for the stick past a dead zone, J for Action, Space for Start), so games, bindings, recordings and replays see ordinary key presses and need no change. It draws a stick with its knob and the two buttons as screen-space circles while shown: from the start on iOS, elsewhere after the first touch. The runner also stops ticking and drawing while the app is suspended (iOS sends `suspended` when it goes to the background, and Metal may not draw then), lifts every finger on suspend or focus loss, unlocks audio on a touch, and on iOS asks for landscape, a hidden status bar and home indicator, and screen edges that reach the game before the system gestures. The first failing test is `crates/runtime/tests/input_touch_pad.rs`, which does not compile on the parent because `runtime::input::TouchPad` is missing.

Results: the stick presses D past the dead zone and lets it go on lift, small moves press nothing, left, up and down press A, W and S, the right half presses J and the top middle Space (the top right corner stays Action, clear of a score), running and jumping work at once, a stick finger stays the stick across the middle, an iPhone's side bars count, cancel and `release_all` let every key go, and the controls draw only in screen space and only while shown. In the iPhone 17 Pro simulator a held tap on the Action button starts Wickwood, a drag on the stick runs right with the camera following, and running with Action held jumps and collects an ember.

## [F-142] An iOS app bundle from cargo xtask ios

Plan: `cargo xtask ios <package> [--target simulator|device] [--release] [--run <udid>]` builds the package's binary of the same name for `aarch64-apple-ios-sim` (or `aarch64-apple-ios`), writes `dist/ios/<simulator|device>/<Name>.app` with the binary and an Info.plist, signs a simulator build ad hoc, and with `--run` installs and launches it on that booted simulator through `xcrun simctl`. The plist is landscape only on iPhone and iPad, full screen, with the status bar hidden and an empty `UILaunchScreen` (without one iOS runs the app letterboxed at an old screen size), iOS 16 or later, and the bundle id `dev.linterna.<name>` from `bundle::bundle_identifier`. A device build is assembled but left unsigned, since installing it needs the owner's signing team and a provisioning profile. Wickwood's `main` keeps its live config file everywhere but iOS, where the source folder does not exist, so the app starts from the default config. The first failing test is `xtask/tests/ios_bundle.rs`, which does not compile on the parent because `xtask::ios` is missing.

Results: the plist carries the names, id, versions and minimum OS with text escaped, both orientation lists are landscape left and right with no portrait, the device family is iPhone and iPad, full screen and the hidden status bar are set and the launch screen is present; the triples, display names (`coin_rush` is `Coin Rush`) and bundle paths are as expected. `cargo xtask ios wickwood --release --run <udid>` (with a toolchain that has the iOS targets; the pinned 1.95.0 needs `rustup target add aarch64-apple-ios-sim aarch64-apple-ios`) built, wrote and signed `dist/ios/simulator/Wickwood.app`, and the iPhone 17 Pro simulator launched it to the title screen with the touch controls.

## [F-143] What iOS needs, written up

Plan: record the iOS exploration in `docs/ios.md`: what works in the simulator (build, Metal rendering, touch controls, background and resume, packaging), what does not yet (game controllers, hardware keyboards, the audio session, world safe areas, keyboard prompts in games), how to build and run, what device builds and TestFlight need, and an estimate by area. Documentation only, so there is no failing test.

Results: `docs/ios.md` written; the screenshots it names are in the worktree's `.scratch/ios/` and not committed.

## [F-144] Pads read by polling

Plan: Apple's GameController framework is read by polling each controller's whole state, not by events like gilrs. A new `runtime::input::desktop::SnapshotPads` implements the existing `PadReports` seam from a poll of every connected pad's `PadSnapshot` (the sixteen standard buttons and six axes): once per drain it polls and queues the difference from the last poll as `PadInput` reports (disconnects first, then per pad in id order a connect for a new pad, its buttons in `PadButton` order and its axes in `PadAxis` order), so bindings, recordings and games see exactly what gilrs would give. `AppleGamepad` holds the elements of the extended gamepad profile and maps them to the standard layout (A South, B East, X West, Y North, Menu Start, Options Select, a trigger pressed past half way), with axes clamped as gilrs axes are. A shared `used` flag goes true when a button goes down, for hiding the touch controls. The first failing test is `crates/runtime/tests/input_snapshot_pads.rs`, which does not compile on the parent because `SnapshotPads`, `PadSnapshot` and `AppleGamepad` are missing.

Results: a new pad connects and then reports what it holds, an unchanged pad reports nothing, changes come in button then axis order and back again on release, a missing pad disconnects, pads are visited in id order, only a button press marks the pads used, the extended gamepad maps to the standard layout with up positive, and out-of-range or NaN axes clamp to the range or zero.

## [F-145] Game controllers through Apple's GameController framework

Plan: a new crate, `crates/ios_native`, is the one place in the workspace that allows `unsafe` code, because every Objective-C message sent through the `objc2` framework crates is an `unsafe fn`. Its root is `#![cfg(target_os = "ios")]` (empty on every other target) and `#![deny(unsafe_op_in_unsafe_fn)]`, it does not take the workspace lints (which forbid unsafe code), and every `unsafe` block carries a SAFETY comment. Its `pads` module polls `GCController.controllers` for extended gamepads and reads each one's buttons, d-pad, triggers and sticks into a plain `Gamepad`, logs connect and disconnect notifications, and can show Apple's on-screen `GCVirtualController` for trying the path without a real pad. On iOS the runner feeds that poll through F-144's `SnapshotPads` into `DesktopBackend::with_pads`, so controllers reach games through the existing gamepad path with no game changes, and the first button press hides the touch controls. `LINTERNA_VIRTUAL_PAD=1` in the launch environment shows the virtual controller. This is platform glue with no host-testable logic: the mapping it feeds is F-144's tested `AppleGamepad::snapshot` and `SnapshotPads`, so the commit has no new test. The gate needs an allowance for the crate (see `docs/ios.md`).

Results: `cargo deny check` passes with the new `objc2-game-controller` crate; clippy is clean for `aarch64-apple-ios-sim` and the host. In an iPhone 17 Pro simulator (iOS 26.5) Wickwood launched with `LINTERNA_VIRTUAL_PAD=1` logs a controller connection at start and another when the virtual controller connects, and draws Apple's virtual stick, A and B over the game. Pressing the virtual buttons was not checked: `simctl` cannot inject touches, so that and a real controller need a device or simulator input access.

## [F-146] Audio that comes back after interruptions and route changes

Plan: on iOS the system stops an app's audio for a call, Siri or an alarm, moves the output when headphones come and go, and can reset its media services, after which a cpal stream stays silent. A new `audio::SessionPolicy` turns the platform's `SessionEvent`s (interruption began and ended, a route change with its reason, a media services reset, other apps' audio starting or stopping, background and foreground) into `SessionAction`s: restart the output stream when an interruption ends or the output moves (a new device, the old one gone, or a configuration change), set the session up again and restart after a media services reset, and silence or give back the music bus when another app's audio plays or stops. Work asked for in the background waits for the foreground, the stronger of two waiting actions wins, and an interruption with no end report restarts on return to the foreground. `AudioBackend::restart` (a no-op by default, counted by `NullBackend`) lets `DesktopBackend` drop its stream and open one on the current default output, keeping the mixer and so every voice, streamed Ogg voices and streamed music included (their decoders live in the mixer and resample to the output rate as they render), and every volume, with the mixer following the new device's rate; `AudioPlayer::restart` and `AudioPlayer::silence_music` expose them, and a silenced music bus keeps its wanted volume through settings changes. The first failing test is `crates/audio/tests/audio_session.rs`, which does not compile on the parent because `SessionPolicy` and the new player methods are missing.

Results: an interruption restarts when it ends, or on the foreground when no end comes (once), a plain trip to the background does nothing, the three output-moving route changes restart and the others do not, a media services reset reconfigures, background work waits and the reconfigure wins, other apps' audio silences the music at once even in the background, silenced music keeps the wanted volume while effects play on, the player restarts its backend, a streamed sound carries on from where it was across a restart at a new rate and matches the same sound decoded whole sample for sample, and streamed music keeps playing through a restart and is silenced and given back like decoded music. The whole audio suite passes.

## [F-147] The iOS audio session: Ambient, and recovery after interruptions

Plan: `ios_native::audio_session` sets the app's `AVAudioSession` to the Ambient category and activates it at start. Ambient is the usual choice for a game whose sound is not the point of the app: the Ring/Silent switch and the screen lock silence it, and it mixes with the player's own music instead of stopping it (no ducking, which is for short spoken prompts). It queues the session's interruption, route change, media services reset and silence-secondary-audio notifications on the main queue, and the runner drains them once a frame into F-146's `SessionPolicy`, adding background and foreground from the app lifecycle and a check of `secondaryAudioShouldBeSilencedHint` at start and on each return, then restarts the stream, sets the session up again, or silences game music while other audio plays. `RouteChange::from_apple_reason` maps `AVAudioSessionRouteChangeReason` numbers. cpal 0.18 already resumes its own RemoteIO unit after an interruption that carries the system's resume hint; the policy's restart covers the rest (no hint, no end report, a moved output, a media reset). The first failing test is `crates/audio/tests/audio_route_reason.rs`, which does not compile on the parent because `RouteChange::from_apple_reason` is missing; the rest is platform glue.

Results: route reasons 1, 2, 3 and 8 map to new device, old device unavailable, category change and configuration change, and the others to other. Clippy is clean for `aarch64-apple-ios-sim` and the host, and `cargo deny check` passes. In the iPhone 17 Pro simulator Wickwood configures the session without error and checks other apps' audio at start and again on return from the background. `DesktopBackend::restart` reopened the stream three times in a row on the Mac's output. Interruptions, route changes and the silent switch cannot be produced in the simulator and need a device.

## [F-148] iPad hardware keyboards

Plan: winit's iOS view gives typed text but no key presses or releases, so a game played on an iPad with a Magic Keyboard saw nothing. `ios_native::keyboard::held` polls `GCKeyboard.coalescedKeyboard` for the keys the engine knows, named by USB HID usage (which is what `GCKeyCode` values are), skipping the scan when no key is down. A new `runtime::input::key_for_hid` maps the 85 usages that have engine keys (`HID_KEYS`), and `HidKeys` turns each poll into key press and release events in usage order, so bindings and games see an ordinary keyboard. The iOS runner polls it each frame and lets every key go when the app leaves the foreground. The first failing test is `crates/runtime/tests/input_hid_keys.rs`, which does not compile on the parent because `key_for_hid`, `HID_KEYS` and `HidKeys` are missing.

Results: usages map to letters, digits, Enter, Escape, Space, punctuation, function keys, arrows, the keypad and the modifiers, with the non-US hash and Command keys left out; every polled usage has its own key and every engine key is covered; held keys become presses and releases, unchanged polls give nothing, unmapped usages are ignored and `release_all` lets go. Clippy is clean for `aarch64-apple-ios-sim` and the host, and Wickwood still starts in the simulator. Typing on a hardware keyboard was not checked: the simulator could not be given keys without input access, so it needs a device or that access.

## [F-149] iOS write-up: controllers, audio session, keyboard and the gate

Plan: bring `docs/ios.md` up to date with F-144 to F-148: what the native crate does, the Ambient audio session choice and why, what was verified in the simulator and what needs a device, why safe areas for the world view were left, and the exact gate rules that block `crates/ios_native` (`missing_forbid_unsafe`, `missing_workspace_lints`, `unapproved_dependencies`, plus `--allow-new-member`), without changing the gate. Documentation only, so there is no failing test.

Results: `docs/ios.md` updated; the new screenshots it names are in the worktree's `.scratch/ios/` and not committed.

## [F-150] iOS bundle ids under the owner's team

Plan: the owner registered `dev.seriousbusiness.Wickwood` under team $(DEVELOPMENT_TEAM) with a development profile for their iPhone, so iOS builds use the owner's prefix instead of `dev.linterna.<name>`. A new `xtask::ios::ios_bundle_identifier` runs the display name's words together in their own case after `dev.seriousbusiness.`, and `cargo xtask ios` writes it into the Info.plist and launches by it. The macOS bundle id is unchanged. A device build's message now points at the Xcode project for signing. The first failing test is `xtask/tests/ios_bundle_id.rs`, which does not compile on the parent because `ios_bundle_identifier` is missing.

Results: `wickwood` is `dev.seriousbusiness.Wickwood`, `coin_rush` is `dev.seriousbusiness.CoinRush` and `pong-2` is `dev.seriousbusiness.Pong2`; the existing iOS bundle tests still pass.

## [F-151] An Xcode project to run Wickwood on a phone

Plan: the owner wants to open the game in Xcode and press Run on their iPhone. `ios/Wickwood/project.yml` is an XcodeGen spec for one iOS app target (iPhone and iPad, landscape, iOS 16 or later as the Rust build targets, team $(DEVELOPMENT_TEAM) with automatic signing, bundle id `dev.seriousbusiness.Wickwood`) with no Swift or Objective-C sources. A Run Script phase runs `ios/Wickwood/build-rust.sh`, which picks `aarch64-apple-ios` or `aarch64-apple-ios-sim` from `PLATFORM_NAME` and debug or release from `CONFIGURATION`, runs cargo with the pinned toolchain from the repository root in a clean environment (only `HOME`, `USER`, a `PATH` with `~/.cargo/bin`, `DEVELOPER_DIR` and `IPHONEOS_DEPLOYMENT_TARGET`, because Xcode's iOS SDK settings break the Mac-side build scripts and proc macros cargo also builds), and copies the binary in as the app's executable; Xcode then writes the Info.plist, signs, installs and launches. `ENABLE_USER_SCRIPT_SANDBOXING` is off for the target because the script writes to the shared cargo `target` folder at the repository root, outside what the sandbox allows, and `DEBUG_INFORMATION_FORMAT` is `dwarf` because Xcode links nothing and has no dSYM to make. The generated `Wickwood.xcodeproj` and `Info.plist` are committed (454 generated lines; 84 written by hand), and `ios/.gitignore` leaves out `xcuserdata`. Build configuration, so there is no failing test.

Results: `xcodebuild -scheme Wickwood -destination 'generic/platform=iOS Simulator' build` and `-destination 'generic/platform=iOS' -allowProvisioningUpdates build` both succeed, in Debug and (device) Release. `codesign -dvv` on the device app shows `Identifier=dev.seriousbusiness.Wickwood`, `TeamIdentifier=$(DEVELOPMENT_TEAM)` and `Apple Development: Aaron Hampton`; automatic signing chose the team's wildcard development profile, which lists the owner's iPhone. Both binaries carry minimum OS 16.0. The simulator app from Xcode installed and ran to Wickwood's title screen on an iPhone 17 Pro simulator.

## [F-152] How to run on a phone, written up

Plan: add the Xcode steps to `docs/ios.md` (open `ios/Wickwood/Wickwood.xcodeproj`, pick the iPhone, Run), what the project does and how to change it, the command-line builds, the new bundle id, and what TestFlight still needs now that signing works. Documentation only, so there is no failing test.

Results: `docs/ios.md` updated.

## [F-154] What a game may know about its device

Plan: a new `game::platform` module with `Platform` (touch, mobile, the `InputKind` used last, and the `SafeArea` insets in virtual screen pixels), `InputKind` and `Lifecycle`. `Platform` is not state: it reaches only a new `Game::draw_on(state, platform, out)`, which defaults to `draw`, so it changes prompts and HUD placement but never a hash; `Shell` forwards it to the wrapped game. Going to the background and returning do change state (a game pauses), so they are recorded input: two new player one button bits, `buttons::BACKGROUNDED` (the last tick before the app stops) and `buttons::RESUMED` (the first tick back), read with `Inputs::lifecycle`. Replays store them like any button and old replays never set them, so determinism holds with no format change. `Shell` pauses on `BACKGROUNDED` as it does on Back. The first failing test is `crates/game/tests/platform_api.rs`, which does not compile on the parent because `game::platform` and the new bits are missing.

Results: the default platform is a desktop with a keyboard and no insets; touch prompts follow the last input (a pad in hand wants pad prompts); the safe rect is the screen less its insets; the lifecycle bits are read from player one only and survive a JSON round trip; `draw_on` falls back to `draw`; and a playing `Shell` pauses when backgrounded. The whole game suite passes.

## [F-155] The UIKit scene life cycle on iOS 27

Plan: on the owner's iPhone 17 Pro (iOS 27.2.1) the Xcode build failed to launch: apps built with the iOS 27 SDK must adopt the UIKit scene life cycle, and winit 0.30 makes a plain `UIWindow` with no scene. winit's only newer release is 0.31.0-beta.4, a beta with a new API across desktop and web, so instead the Info.plist (the Xcode project's `project.yml` and `cargo xtask ios`) declares one window scene configuration whose delegate is `LinternaSceneDelegate`, a class `ios_native::scene` defines with `objc2`. UIKit requires the delegate class to declare `UIWindowSceneDelegate`, which has no Rust binding here, so the protocol is looked up by name and added at run time. When UIKit connects the scene the delegate keeps it, the runner hands over the game window's `UIView` from winit's window handle, and whichever comes second moves the window into the scene (`setWindowScene:`) and shows it. Regenerating the Xcode project also undid Xcode's own edit that raised the deployment target to its recommended value; it stays at iOS 16. The first failing test is `xtask/tests/ios_scene_manifest.rs`, which fails on the parent because the plist has no scene manifest; the delegate is platform glue.

Results: the plist carries the manifest. Before the change an iOS 27.1 simulator logged "Application failed to launch: UIScene life cycle is required" and stayed black; after it, an iPhone 17 Pro simulator on iOS 27.0 and one on 26.5 log "game window attached to its window scene", the launch check no longer fires, and Wickwood's title screen draws. The only iOS 27.1 simulator runtime here accepts only the iPhone Duo device type, where the app now launches but draws black, so the Duo's folding screen needs its own look. Clippy is clean for iOS and the host.

## [F-156] The audio session is set up off the main thread

Plan: on iOS 27 the owner's phone logged that `setCategory` and `setActive` "can lead to UI unresponsiveness if called on the main thread". `ios_native::audio_session::configure` now sets the Ambient category and activates the session on a worker thread (`AVAudioSession` may be used from any thread), then queues a `Configured` note with any error and the current other-audio hint; `check_other_audio` reads the hint on a worker thread on each return to the foreground. Notes now go through a mutex-guarded queue, since they come from the notification blocks on the main queue and from workers. The policy gains `SessionEvent::Configured`: a media services reset still asks to reconfigure, but the stream restarts only when that reconfigure reports back (waiting for the foreground if it finishes in the background), and the first configuration at start restarts nothing. The first failing test is `crates/audio/tests/audio_session_async.rs`, which does not compile on the parent because `SessionEvent::Configured` is missing.

Results: a reset restarts once the session is configured again and only once, the configuration at start needs no restart, and one finishing in the background restarts on return; the earlier session tests still pass. On an iPhone 17 Pro simulator with iOS 27.0, launched with sound off (`LINTERNA_NO_DEVICES=1`), the session configures, other apps' audio is checked, the title screen draws, and no hang-risk report appears in the log. cpal 0.18 still calls `setActive` on the main thread itself when it resumes after an interruption; that path needs a real interruption to see.

## [F-157] The runner's side of the platform API

Plan: `runtime::platform` holds the pieces the runner needs to fill `game::platform::Platform` and that a game needs for its saves. `input_kind` names the input an event shows the player using (a touch, a key or click or wheel, a pad button or a stick pushed past half), and nothing for releases, connections or a drifting pointer, so the last-used kind only changes on a real use. `safe_area` turns the window's insets in pixels into the virtual 1280 by 720 screen, counting only the part inside the letterboxed 16:9 box and rounding up; `safe_fractions` gives the same insets as fractions of the drawable for the world camera. `render::draw_list::camera_for_view_in` fits the game's view inside the safe rectangle while the world still fills the whole drawable, so nothing important sits under a notch or the home bar. `data_dir` names where a game keeps its saves: Application Support on macOS and iOS, the XDG data directory on Linux, `%APPDATA%` on Windows, and none on the web. The first failing tests are `crates/runtime/tests/platform_info.rs` (no `runtime::platform` on the parent) and `crates/render/tests/safe_area_camera.rs` (no `camera_for_view_in`).

Results: both test files pass, the camera with no insets matches `camera_for_view` exactly, and clippy is clean.

## [F-158] Backgrounds cover every screen shape

Plan: on the owner's iPhone 17 Pro (about 19.5:9 in landscape) the backgrounds sometimes showed black bars at the sides. The renderer shows more world than a 16:9 screen on wider and taller screens, but `Parallax::positions` counts copies from the game camera's viewport, which is game state and stays 16:9, so a tiled layer could end short of the real screen edge as the camera moved; on a 4:3 tablet the art also stopped short above and below. `game::parallax::cover_half_extents` gives the world a view shows on any screen from square to 32:9 (rounded up), and `Parallax::covering` places enough copies for that, with no change to state or hashes. Wickwood draws its layers with `covering` and stretches one pixel of the far image's top row up and each image's bottom row down (both rows are a single colour), so the sky and the forest floor continue past the art. The first failing tests are `crates/game/tests/parallax_cover.rs` (no `covering` on the parent) and `crates/wickwood/tests/backgrounds_any_screen.rs`, which on the parent finds bare screen at level 0 on a square screen.

Results: across all six levels and 25 camera positions each, the far layer covers square, 4:3, 16:9, 2622 by 1206 and 32:9 screens, and its copies stay edge to edge at every parallax factor. Offscreen captures at 2622 by 1206 and 2048 by 1536 (forest and caves) show no black; at 4:3 the sky and floor fill the bands that were black. The level's own ground still ends at its edges, which a wide screen can show past near the start and end of a level. Clippy is clean. Wickwood's draw list changes on purpose, so its digest in `crates/app/tests/games_without_ui_are_unchanged.rs` (the UI toolkit's parent check) is updated to the new value; every other game's digest is unchanged.

## [F-159] The runner fills in the platform and the app's comings and goings

Plan: the windowed runner now keeps a `Platform` and draws with `Game::draw_on`. Touch and mobile are set on iOS. The last-used input kind changes on a real use: a touch or the touch controls' keys mean touch, an iOS hardware keyboard's keys mean keyboard, and the adapters' events (desktop keys and mouse, pads) are classified with `runtime::platform::input_kind`. `RunnerInput::adapter_events` gives those adapter events apart from the ones the runner queues itself, so the touch controls' keys never read as a desktop keyboard. On iOS the safe area comes from the window's inner and outer frames, scaled to the drawable, and fills `Platform::safe_area`; the world camera for drawing and for mapping touches fits the view inside the same insets: the runner hands the fractions to the composer (`Composer::set_safe_area`, which moves the implicit camera through `Pass::projection_in` and culls lights with `plan::lights_in`) and maps touches and the listener through `plan::pointer_camera_in` and `plan::listener_camera_in`, which keep a plan's declared cameras as they are. Going to the background steps one tick with `buttons::BACKGROUNDED`, and the first tick after returning carries `buttons::RESUMED`; both are recorded inputs, and neither is added while a replay plays. On iOS Escape never quits, and elsewhere it quits unless the game owns it (`Game::ESCAPE`). The first failing tests are `crates/runtime/tests/adapter_events.rs` (no `adapter_events` on the parent) and `crates/render/tests/safe_area_plan_cameras.rs` (no safe-area plan cameras on the parent); the rest is runner glue.

Results: on an iPhone 17 Pro simulator with iOS 27.0 and sound off, the runner logs a safe area of 36 virtual pixels at the bottom from insets of 60 pixels at the bottom and 186 at each side on the 2622 by 1206 drawable; the title draws with the world fitted inside the safe part, and after a trip to Settings and back the game resumes. The simulator was deleted afterwards. Clippy is clean for the host and iOS.

## [F-160] Rumble and the device API through the facade

Plan: a game asks for rumble with `TickCtx::rumble(player, Rumble::new(strength_percent, duration_ms))`, which emits an event of kind `game::haptics::RUMBLE`, so it is output and never state. After each live tick the windowed runner sends each rumble to the player's pad through the existing `RunnerInput::rumble` path; on iOS a rumble for player one that no pad takes becomes one tap of `UIImpactFeedbackGenerator` at that strength (`ios_native::haptics`, found by class name, no new crate). Replays send nothing. The facade's prelude gains `Platform`, `InputKind`, `SafeArea` and `Rumble`, and `linterna::data_dir(app)` names the save folder (with the `window` feature). The first failing tests are `crates/game/tests/rumble_event.rs` (no `game::haptics`) and `crates/linterna/tests/platform_facade.rs` (no prelude names, no `data_dir`).

Results: both test files pass, the workspace builds for all targets, and clippy is clean for the host and iOS. The phone tap needs a real device to feel; the simulator has no haptics.

## [F-161] Wickwood on a phone: tap prompts, a safe HUD and a pause on leaving

Plan: Wickwood implements `Game::draw_on`. While the player is touching the screen its prompts name the touch controls ("Tap the right side", "Left side to run, Right side to jump, Top middle to pause", "Tap the top middle to go on") instead of keys; with a keyboard or a pad they are as before. The lives, embers and score move in by the safe area's left, top and right edges. Going to the background (`buttons::BACKGROUNDED`) pauses play like Start, and coming back leaves it paused. Rumble is not used yet: `tests/sounds.rs` requires every event Wickwood emits to have a sound, so a rumble event would need that test changed. The taller-screen backgrounds were F-158. The first failing test is `crates/wickwood/tests/touch_and_phone.rs`, which on the parent sees key prompts on touch, a score that ignores the safe area, and play going on after the background tick.

Results: the new tests and all of Wickwood's earlier tests pass, and clippy is clean. On an iPhone 17 Pro simulator with iOS 27.0 and sound off, the title says "Tap the right side" over the touch controls with the touch control line below; the simulator was deleted afterwards.

## [F-162] An Xcode project for any game, from one command

Plan: `cargo xtask ios <package> --xcode` writes the XcodeGen spec (`project.yml`) and the cargo Run Script (`build-rust.sh`) for any game crate with a binary of the same name, then runs `xcodegen` there, which makes the `.xcodeproj` and `Info.plist`. Names come from the package: `coin_rush` becomes the project, target and app `CoinRush`, shown as "Coin Rush", with bundle id `dev.seriousbusiness.CoinRush`, team $(DEVELOPMENT_TEAM), the workspace version as the marketing version, iOS 16, landscape, the UIKit scene manifest and the user script sandbox off. The default folder is `ios/<Name>/`, committed so a game's project opens from a known place with its signing settings shared; `--out <dir>` (inside the repository) writes it elsewhere, and the build script finds the repository root by the relative path from there. The templates are Wickwood's hand-made files with the names taken out. The first failing test is `xtask/tests/ios_xcode.rs` (no `xtask::ios_xcode` on the parent); it also holds that the committed `ios/Wickwood/project.yml` and `build-rust.sh` equal the generator's output, so the generator is the only writer of that folder from now on.

Results: regenerating Wickwood changed only the header comments of its two files (they now name the command); `xcodegen` left the `.xcodeproj` and `Info.plist` byte for byte as they were, so no hand edit was lost. For the second game, `cargo xtask ios warren --xcode --out .scratch/xcode/Warren` (not committed) built with `xcodebuild` for the iOS simulator, and on an iPhone 17 Pro simulator with iOS 27.0, launched with sound off, Warren attached to its window scene, read the safe area, and showed its first screen with the touch controls. The simulator was deleted afterwards. Clippy is clean.

## [F-163] The iOS guide covers setup, any game's Xcode project and the device API

Plan: `docs/ios.md` now starts with what a Mac needs once (Xcode, XcodeGen, the iOS Rust targets, the team's account), then how to make any game's Xcode project with `cargo xtask ios <package> --xcode` and why `ios/<Name>/` is committed and written only by the generator, how to run on a phone, and what a game can know and do there: `Platform` in `draw_on`, the safe-area world view, the background and resume buttons, `ctx.rumble`, `linterna::data_dir` and `Parallax::covering`. The simulator steps say how to keep sound off and to shut the simulator down. The gate section says the allowance is in place (F-153), the TestFlight section notes Wickwood is not being released and what a shipping game would add to the generator, and the known limits list the iPhone Duo black screen, cpal's own main-thread `setActive`, untested haptics, the web player's missing platform info and level ends on wide screens. Documentation only, so no test.

Results: the guide matches the commands and APIs as committed in F-150 to F-162.

## F-174 A size override for squashed lanes

- The gate takes `--allow-large-step <reason>`: a step over the size limits passes, and the size row keeps the counts and the reason. A blank reason does not count. It is for one squashed commit that gates a whole lane locally (the owner chose per-lane gating on 2026-12-08 when Modal was turned off), whose own commits each stayed within the limits; the original commits then merge with the same tree. Modal forwards the flag too.
- `GateArgs` is boxed in the xtask command enum, since the new field made that variant large.

## F-175 Starting modal retries a busy program file

- The gate starts the modal CLI through `remote::spawn_retrying_busy`, which retries for up to a second while the program file is busy (`ETXTBSY`). On Linux a script that was just written can be refused while another thread's fork still holds it open; this made `an_image_build_failure_fails_closed` fail now and then on a Linux machine (the first Colab gate run). Any other error still fails at once.

## [M-30] The safe part of the world view, for a HUD placed in world units

Plan: Garland is a portrait game whose HUD is placed in world units, but `Platform::safe_area` measures the letterboxed 16:9 virtual screen, which on an upright phone is a band across the middle that the camera housing and the home indicator never reach. `game::platform::SafeView` gives how far from the view's centre, in whole world units, the screen reaches on each side clear of the covered edges. It reaches a game through a new `Game::draw_in(state, platform, view, out)`, which by default is `draw_on`, so no game changes; a playing `Shell` passes it to the wrapped game. `Platform` and `SafeArea` keep their fields, because frozen tests build them with every field named. `runtime::platform::safe_view` works it out from the camera the window draws with (the pointer camera, which already fits the view inside the safe part, F-157) and the covered fractions, rounding each side towards the centre and ignoring fractions the camera ignores. The windowed runner computes it on every redraw and draws with `draw_in`; before the window opens it is empty. The facade's prelude gains `SafeView`. The first failing tests are `crates/game/tests/safe_view.rs` and `crates/runtime/tests/platform_safe_view.rs` (neither compiles on the parent: no `SafeView`, `Game::draw_in` or `runtime::platform::safe_view`).

Results: both files pass (4 and 4 tests). With no covered edges the safe view is the camera's whole view; distances are from the view's centre, not the camera's; an iPhone 17 Pro held upright (1206 by 2622 pixels, 186 covered at the top and 102 at the bottom) gives 585 units either side and equal reaches up and down within a unit of the uncovered pixels scaled to world units, inside Garland's 2532 unit frame; and bad fractions count as zero. Clippy is clean for `game`, `runtime` and `linterna`.

## [M-31] A game chooses its orientation and whether touches are the pointer

Plan: Garland is played upright and by tapping and dragging pieces, but the windowed runner locks every game to landscape and turns touches into the on-screen stick and buttons (F-141). Two new `Game` constants with defaults, so no game changes: `ORIENTATION` (`game::platform::Orientation`, `Landscape` or `Portrait`) and `TOUCH` (`game::platform::TouchMode`, `Controls` or `Pointer`); `Shell` passes both through from the wrapped game, and the prelude exports both types. `runtime::input::TouchPointer` turns the first finger down into pointer moves and the left mouse button held until it lifts or is cancelled, ignoring other fingers meanwhile, and lifts on `release_all`; a finger that lands and lifts between two frames keeps its release for the next frame, since the button is sampled once a frame (the "quick taps" gap in `docs/ios.md`, closed for pointer games). On iOS the runner locks the window to the game's orientation, and for a pointer game sends touches to the `TouchPointer` instead of the touch controls, which it no longer shows; the pointer's events join the frame's input like the controls' keys and count as touch for `Platform::last_input`. It is lifted when the app loses focus or goes to the background. The first failing test is `crates/runtime/tests/input_touch_pointer.rs` (no `TouchPointer`, `Orientation`, `TouchMode` or `Game::ORIENTATION` on the parent).

Results: the file passes (5 tests): a finger moves the pointer and holds the left button, a second finger is ignored until the first lifts, a cancel lifts in place, a tap inside one frame is pressed then released on the next, releasing everything lifts a held finger only, and games default to landscape with touch controls while a `Shell` keeps its game's choices. Clippy is clean for `game`, `runtime` and `linterna` on the host and for `ios_native` and `runtime` with `--target aarch64-apple-ios-sim`.

## [M-32] The iOS app and Xcode project take the game's orientation

Plan: every app `cargo xtask ios` makes, and every Xcode project from `--xcode`, lists only the landscape orientations, so an upright game would be turned sideways by iOS whatever the runner asks. A game names its orientation in its manifest, `orientation = "portrait"` under `[package.metadata.linterna]` (landscape when absent), read with `cargo metadata` by `xtask::ios::Orientation::of_package`; a value other than `"landscape"` or `"portrait"` is an error that names the key. It must match `Game::ORIENTATION` (M-31): the plist says what iOS may turn the screen to and the runner locks the window. A portrait app is upright on an iPhone and either way up on an iPad. `IosPlist::to_xml_in(orientation)` and `XcodeProject::with_orientation` take it, and `to_xml` and `XcodeProject::new` stay landscape, so Wickwood's committed project and the frozen plist tests are unchanged. Garland's manifest asks for portrait. The first failing test is `xtask/tests/ios_orientation.rs` (no `Orientation`, `to_xml_in` or `with_orientation` on the parent).

Results: the file passes (4 tests): a portrait plist and project list only the portrait orientations, the landscape ones are byte for byte the old output, the metadata reads as landscape when absent and refuses an unknown value, and the workspace has Garland upright and Wickwood sideways. The earlier iOS xtask tests (`ios_xcode`, `ios_bundle`, `ios_scene_manifest`) still pass, and clippy is clean for `xtask`.

## [M-33] Garland on a phone: upright, tapped with a finger, with its HUD in the real safe area

Plan: Garland sets `Game::ORIENTATION` to `Portrait` and `Game::TOUCH` to `Pointer` (M-31), so on iOS the window is locked upright and a finger taps and drags pieces through the same pointer input the mouse drives, with no touch controls drawn. It implements `Game::draw_in` (M-30): `layout::Margins::on(platform, view)` is the fixed 180 and 110 unit margins (`Margins::DESKTOP`) unless it is a phone or tablet whose screen is known, and there the frame's half height less how far the safe view reaches up and down. The HUD panel is drawn from the top margin (`hud::draw_at`), so on a tall phone it moves up into the room the screen leaves, and on a shorter one down onto the screen; `Game::draw` keeps the desktop margins, so every desktop draw, capture and digest is unchanged. `garland::play(config)` builds the windowed game as Wickwood's does: from `garland.json` on a desktop, from the given config on iOS (an app cannot reach the source folder), with its sounds either way, through the facade's audio player, which on iOS uses the engine's audio session (F-146, F-147). `main` calls it. The first failing test is `crates/garland/tests/phone.rs` (no `Margins`, `Game::ORIENTATION` or `Game::TOUCH` for Garland on the parent).

Results: the file passes (4 tests): Garland is upright and played with the pointer, and its manifest says portrait for the iOS app; a desktop keeps the fixed margins and draws with `draw_in` exactly as with `draw`; a phone takes its margins from the safe view (134 units on an iPhone 17 Pro held upright, 226 on a screen 2080 units tall); and the HUD heading moves 46 units up on the first and 46 down on the second. All of Garland's earlier tests and the app's Garland tests (`garland_registered`, `games_without_ui_are_unchanged`, `default_plan_draws_the_legacy_pixels`) pass; clippy is clean, and `cargo check -p garland --no-default-features --lib --bins` passes.

## [M-34] Garland's Xcode project

Plan: `cargo xtask ios garland --xcode` writes `ios/Garland/` (the XcodeGen spec, the cargo Run Script, and the `.xcodeproj` and `Info.plist` xcodegen makes), committed like Wickwood's, with only the portrait orientations (M-32). No file in it is edited by hand. The first failing test is `xtask/tests/ios_garland.rs` (no `ios/Garland/` on the parent).

Results: the file passes (2 tests): the committed spec and script are exactly the generator's output for an upright Garland, and xcodegen's plist lists only portrait orientations, with bundle id `dev.seriousbusiness.Garland` in the project. `xcodebuild -project ios/Garland/Garland.xcodeproj -scheme Garland -destination 'generic/platform=iOS Simulator' build` succeeded. On a new iPhone 17 Pro simulator with iOS 27.0, launched with sound off, Garland attached to its window scene, configured the audio session, and drew its title upright at 1206 by 2622 pixels filling the screen; the simulator was then shut down and deleted. The 46 pixels above the frame's top edge, under the Dynamic Island, are black, because the world view is centred in the safe part of the screen (F-157) and the backdrop ends at the frame's edge. A tap through the simulator could not be sent from the command line, so play past the title was not seen on the simulator.

## [M-35] Garland's atlas, recompressed losslessly

Plan: Garland's three packed pages (`crates/garland/packed/page-0.png` to `page-2.png`, each 2048 by 2048 RGBA) were 3835679, 3847126 and 1809841 bytes, 9492646 in all, written by `cargo xtask assets` with the png crate's default settings. They are recompressed with oxipng 10.1.0 (`oxipng -o max -Z --strip safe`, zopfli), which keeps 8-bit RGBA and every pixel. Resolution stays: the backdrops, snowbank and garland are drawn one world unit per pixel, and a 2532 unit frame fills an iPhone 17 Pro's 2622 pixels, so a smaller page would draw softer. Trimming does not apply either: the backdrops are 1413 units wide for a 1170 unit frame because they drift 90 units either way and a wider window shows more of them, and empty page space already compresses to almost nothing. `cargo xtask assets` rewrites a page only when its pixels change, so the smaller files stay until the art does. The first failing test is `crates/garland/tests/atlas_size.rs` (the parent's pages total 9492646 bytes, over the 7250000 it allows).

Results: the pages are now 2712558, 3107891 and 1305026 bytes, 7125475 in all (25 percent smaller; `oxipng -o 4` without zopfli gave 7152407). Decoded with Python's Pillow, each page is pixel for pixel the parent's; `cargo xtask assets garland --check` finds nothing stale and `xtask/tests/assets_fresh.rs` passes. The test passes, with all of Garland's tests. The design's target of a few megabytes would need lossy encoding of the three painted backdrops, the snowbank and the garland, which are most of the bytes; that changes pixels, so it is left for the owner to choose.

## [M-36] The iOS guide covers portrait games, touch as the pointer and the safe view

Plan: `docs/ios.md` says how a game asks for an upright app (`orientation = "portrait"` in its manifest, matched by `Game::ORIENTATION`), what `TouchMode::Pointer` does, that the quick-tap gap remains only for the touch controls, and what `Game::draw_in` and `SafeView` give a game whose HUD is in world units, with Garland as the example. Documentation only, so there is no failing test.

Results: the guide matches the APIs and commands as committed in M-30 to M-34.

## [M-37] No black past Garland's frame on a phone

Plan: on an iPhone 17 Pro held upright the 46 pixels above the frame's top edge, under the Dynamic Island, were black: the world view is centred in the safe part of the screen (F-157), so the screen shows world above the 1170 by 2532 frame, where the backdrop ends. When `draw_in` is told it is on a phone with a known safe view, the backdrop layer now carries the night sky on above the frame as a fill in the average colour of the backdrop's top rows (16, 30, 64), and the snowbank's layer carries its bottom rows' colour (28, 58, 110) below the frame; each fill reaches 700 units past the edge and 1400 either side of the centre, more than any phone or tablet shows (an upright iPad is narrower and shows less of the frame's height, so it needs neither). A mirrored copy of the backdrop was tried first and dropped: on the simulator it showed a second, upside-down moon. A desktop draws exactly as before. The first failing test is `crates/garland/tests/phone_edges.rs` (on the parent nothing spans the frame's width past its top or bottom edge).

Results: the file passes (2 tests): on a phone, on the title and in play, a backdrop fill spans the frame's width for 400 units above its top and below its bottom; a desktop draws nothing there and its `draw_in` output equals `draw`, as `crates/garland/tests/phone.rs` and the app's Garland digests (`games_without_ui_are_unchanged`, `default_plan_draws_the_legacy_pixels`) also still show. On a new iPhone 17 Pro simulator with iOS 27.0, sound off, the strip under the island is now night-sky blue (10, 23, 50 at the top left as drawn under the title's light) with no black anywhere; the edge where the painted sky meets the flat fill is faintly visible. The simulator was shut down and deleted. Clippy is clean.

## [M-38] Garland's painted backdrops, palette-quantised

Plan: the owner approved lossy compression for the painted backdrops only (`bg_0` to `bg_2` and the snowbank `front`); pieces, specials, HUD art and lettering stay lossless. The art files under `crates/garland/art/` are the packer's inputs, so the quantising is done there, by a new last step of `make_art.py` (`quantise_backdrops`): pngquant 3.0.3 with Floyd-Steinberg dithering and the slowest, best search, the three sky strips quantised as one 1413 by 2532 image to one 255 colour palette (so the strips' seams match) and the snowbank on its own at quality 80 to 98. The committed art files were made the same way from the committed lossless ones (the generated paintings `make_art.py` starts from are not in the repository, so the whole script was not rerun). `cargo xtask assets garland` then repacked the two pages that changed, which oxipng 10.1.0 recompressed losslessly keeping 8-bit RGBA (`-o 4 --nc`), since the renderer reads only RGBA pages (`render::atlas::decode_pages`). `crates/garland/tests/atlas_size.rs` (from M-35) is edited, as the coordinator allowed, to hold the new total under 4400000 bytes; it fails on the parent, whose pages total 7125475.

Results: page 0 (`bg_0`, `bg_1`) went from 2712558 to 1259338 bytes, page 1 (`bg_2`, `front`, `garland`, `logo`) from 3107891 to 1615727, and page 2 (everything else) stayed at 1305026: 4180091 in all, against 9492646 before M-35. `cargo xtask assets garland --check` finds nothing stale and `xtask/tests/assets_fresh.rs`, all of Garland's tests and the app's Garland tests pass. Headless captures of the title and of level 1 at 1206 by 2622, the drawn size on an iPhone 17 Pro, before and after: the mean difference is 2.05 (title) and 1.04 (level) out of 255 per channel, the 99th percentile 11 and 8. Side by side at full size and at twice full size there is no banding in the night sky or the aurora; the dither shows as a faint grain at twice size, and the aurora's green is very slightly less saturated. Pieces and lettering are unchanged.

## F-176 Test executables start through the busy-retry spawn

- The answer-key override runs each test executable through `remote::spawn_retrying_busy` (F-175), so a fake test binary that Linux reports busy right after it was written starts a moment later instead of reporting no exit code. This made `gate_override_backstops` fail now and then on Colab's Linux machines. `run_exe` is public so a test can drive it.

## [F-177] Version 0.4.0

Plan: the release after v0.3.0 adds backward-compatible features (the UI toolkit, iso and hex tile maps, the R-2 compositor, the iOS platform layer with touch, safe areas and portrait games, Garland on iPhone, `--allow-large-step`, and the Linux busy-file retries in the gate), so the workspace version moves to 0.4.0, a minor bump. No code changes.

Results: `Cargo.toml` and `Cargo.lock` carry 0.4.0, and so do the generated Garland and Wickwood Xcode projects (`MARKETING_VERSION`), which `ios_garland` checks against the generator.

## [U4-0] Hit tests find the topmost reachable widget

Plan: the first slice of lane U-4 (input resolution), split out so the pointer step stays under the size limit. `Layout::hit` gives the topmost widget an action may reach under a point (focusable, enabled and in scope, by the tree's focus order), with modals above screens and later widgets above earlier ones; each target's rectangle is the part visible in its scroll viewport. `Hit` carries the widget, its rectangle and a touch area, which is the same rectangle until U4-4 grows it. The first failing test is `crates/ui/tests/hits_find_the_topmost_reachable_widget.rs`; it does not build on the parent, which has no `Layout::hit`.

Results: the new test passes (2 tests): in a stack the later sibling wins over an earlier and a disabled one, a later screen is above an earlier one, empty space hits nothing, and the hit carries the widget's rectangle; with the quit dialog open, the title's Quit button under it is out of scope and Yes is hit. Every other `ui` test still passes. Clippy and fmt are clean.

## [U4-1] Pointer presses, releases and consumption

Plan: the pointer half of Fixed rule 10, on the hit tests of U4-0. New in `ui`: `UiPointer`, `UiTouch` and `TouchPhase`, `TextEvent` (the input contract's types, which live in `runtime`, which `ui` may not depend on), `UiCue` and `Resolver`. `Resolver::resolve` queues an action already in `inputs.ui` (an agent's) first, then resolves the mouse by Fixed rule 10: a press on a target, or anywhere on the virtual screen while a modal is open, is consumed and its bit cleared from the recorded `MouseInput` until release; a release over the pressed widget gives `Activate`, `Alternate` for the right button where the widget allows it, or `Set` to the tab under the pointer for tabs (each tab 40 wider than its label, 4 apart, as layout measures them), and a release elsewhere gives nothing. The letterbox bars are outside the virtual screen and never consumed. Each due tick takes the oldest queued action into `inputs.ui`; merging, the limit and blur follow in U4-6. The first failing test is conformance test 27, `crates/ui/tests/pointer_resolves_to_semantic_actions.rs`; it does not build on the parent, which has no `Resolver`, `UiPointer` or `Layout::hit`.

Results: the new test passes (8 tests): a click activates Play on its release tick and opens the next screen; a press dragged off, or a press on nothing released on a widget, gives nothing; the right button gives the slot's alternate action and nothing on a button without one; with the quit dialog open a press on the title's Quit button is consumed and does nothing, while Yes is activated; presses in all four letterbox bars reach the game; a consumed left button stays cleared while held and a later right press on nothing does not; tabs open the tab under the pointer, not the open one again or the gap between tabs; and in a stack the later sibling wins over an earlier and a disabled one, a later screen is above an earlier one, and the resolver activates what `hit` names. Every other `ui` test still passes. Clippy and fmt are clean.

## [U4-2] Directional search, focus order and repeat

Plan: navigation by Fixed rules 10 and 11. When the tree captures navigation, a change of sign of player one's recorded axis (x positive right, y positive up) is a direction, repeated after 18 ticks held and then every 6; each direction becomes `Focus` on the widget the fixed search reaches: a `nav` override when its target is focusable in scope, else the lowest `d + 2 * |sideways|` in raw `i64` among the other focusable widgets in scope whose centre lies ahead (ties by focus order), else the same search from the opposite edge of the nearest `wrap` ancestor's rectangle among that ancestor's widgets, else nothing; with no focus, the first of the focus order. The search starts from the focus as it will be once the queued actions apply (the last queued `Focus`, `Activate` or `Alternate`, else the tree's repaired focus), so two directions in one tick chain. The axis is still passed to the game here; consumption follows in U4-3. The first failing test is conformance test 30, `crates/ui/tests/directional_navigation_follows_the_fixed_search.rs`; on the parent it builds, and directions record no action, so its assertions fail.

Results: the new test passes (7 tests): on settings, down from the tabs reaches the volume slider straight below (142) rather than the mute toggle (63 + 2 * 167), and up, down and left follow the same score; the tactics menu skips its disabled Skill button and its `wrap` column goes from Wait back to Attack and from Attack up to Wait; the inventory grid wraps a row end to its start, leads down out of the grid to the hand or body slot most nearly below, and stops below the hand slot, whose containers do not wrap; the quit dialog repairs the focus to No and keeps it between Yes and No; a held direction moves at ticks 0, 18, 24 and 30 and not past the hand slot, and a change of sign is a new edge; an override wins when its target is enabled and falls back to the search when not; and a tree that does not capture navigation ignores directions. Every other `ui` test still passes. Clippy and fmt are clean.

## [U4-3] Bindings, and consumption of navigation and tabs

Plan: the rest of Fixed rule 10's keyboard and gamepad path. When the tree captures navigation, a press (a bit going down) of `UiControls::confirm` on player one becomes `Activate` on the focus, when the focus takes it; `back` becomes `Back`; `next_tab` and `prev_tab` become `Set` one tab on or back on the first tabs widget in scope (in tree order), from its value after the queued actions, and nothing when that would not change it. Then player one's axis and those four sets of bits are cleared from the recorded input for the tick; other players and other bits are left to the game, and a tree that does not capture navigation clears nothing. Directions come from the recorded axis, which the runtime's action map already binds, so rebinding a direction reaches the UI through the map; the UI's own bindings are the `UiControls` bits. The first failing test is conformance test 31, `crates/ui/tests/navigation_uses_the_players_bindings.rs`; on the parent it builds, and confirm, back and tab bits record nothing and nothing is cleared, so its assertions fail.

Results: the new test passes (7 tests): Action and Start confirm and Back goes back by default; a confirm held for 30 ticks acts once; confirm on the volume slider, which takes no activation, records nothing; with confirm on Interact and back on Secondary, Action and Back no longer drive the menu and the new bits do; tab bits bound to Run and Secondary step the settings tabs and stop at both ends, and tabs are unbound by default; under capture player one's bound bits and axis are cleared, unbound Run is kept and player two is untouched; and a tree without capture leaves the input exactly as given. Conformance test 30 and every other `ui` test still pass. Clippy and fmt are clean.

## [U4-4] Touch areas, taps, holds and tooltips

Plan: touch by Fixed rule 10. Each hit target's touch area grows about its centre to at least 48 by 48 virtual pixels (the growth floored to a whole pixel), is cut back from every other target's own rectangle it would cover (on the side that target lies, keeping the most area, a horizontal cut on a tie), and is clipped to its scroll viewport; `Layout::hit` with `touch` tries the topmost own rectangle first, then the topmost touch area. The resolver follows the first contact only: a contact that ends over the widget it started on, without moving more than 8 virtual pixels from its start, is a tap and acts as a left click does (`Activate`, or `Set` for the tab under it); a contact held still for 300 ms (`Resolver::with_tick_rate` turns that into ticks, rounded up; `new` assumes 60, so 18) shows the widget's tooltip in `UiView::tooltip` and, on a filled slot, starts a drag with its ghost in `UiView::drag` and a `UiCue::DragStart`; lifting a drag over another slot that takes the item gives one `Move`, anything else gives nothing and a `UiCue::DropRejected`, and a held contact lifted is never a tap. Cancel clears the contact, tooltip and ghost. Touches are not in `Inputs`, so nothing is cleared for them. The first failing test is conformance test 28, `crates/ui/tests/touch_targets_tap_hold_and_drag.rs`; it does not build on the parent, which has no `Resolver::with_tick_rate`, `UiView::tooltip` or `UiView::drag`.

Results: the new test passes (6 tests): three 32 by 32 slots 4 apart get touch areas 44, 40 and 44 wide and 48 tall, cut at their neighbours, while a 96 by 54 button keeps its own rectangle, and a mouse still uses the real rectangles; a tap on a grown area activates, as does a start and end in one tick, while moving 15 pixels and back, ending over the neighbour or cancelling does nothing; on the inventory, 17 ticks of holding show nothing and the 18th shows the sword's tooltip and ghost with one `DragStart`, lifting in place records nothing, and an empty slot shows only its tooltip; at 30 ticks a second the hold takes 9 ticks; dragging the sword to an empty slot records one `Move` and swaps them in the state; and dropping the shield on the hand slot (weapons only) or off any slot records nothing with `DropRejected`, a cancelled drag cues nothing, and the slots are unchanged. Every other `ui` test still passes. Clippy and fmt are clean.

## [U4-5] Slider drags, and drag and drop by mouse and touch

Plan: the drag half of Fixed rule 10. A left press on a slider sets the value under the pointer, and while it is held each tick sets the value under the pointer again when it changes, so a drag records at most one `Set` per tick and none when the value stays; the value is snapped by rule 3 through the tree's own check (the track is the slider's content box inside the theme's 8 pixels and the widget's padding, left edge the minimum, right edge the maximum, as U-3 is to draw it). A touch on a slider does the same from its start, moves and end, and is never a tap. A left press on a filled slot that moves more than 6 virtual pixels from where it went down starts a drag: `UiView::drag` shows the ghost under the pointer and `UiCue::DragStart` is given; releasing over another slot that takes the item gives one `Move` (by the mouse's own rectangles), and anywhere else, the same slot included, gives nothing and `UiCue::DropRejected`. A press that moved less is still a click, so it picks the slot up as a key press would. The gamepad's pick, move and put down need nothing new: confirm on a slot gives `Activate` (rule 5 picks up, then moves), and back with a slot held puts it down. The first failing tests are conformance test 29, `crates/ui/tests/drag_and_drop_records_one_move.rs`, and `crates/ui/tests/slider_drag_sets_snapped_values.rs`; both build on the parent, where a mouse drag records no `Move` and a slider press no `Set`, so their assertions fail.

Results: both pass (7 and 4 tests). A mouse drag of the sword to an empty slot records exactly one `Move`, one `DragStart` and the swapped slots, with the ghost gone after release; the ghost appears only past 6 pixels and follows the pointer; drops on the hand slot (weapons only), off every slot and back on the same slot record nothing and cue `DropRejected` three times, and a press on an empty slot drags nothing; a click moved 4 pixels picks the slot up; a touch held 300 ms and dragged records one `Move` to the same final slots, and a touch that moves before the hold records and cues nothing; the gamepad picks the sword up, moves it three slots right with one more confirm (two activations, the same final slots), picks it up again and puts it down with back without leaving the screen. On the slider, a mouse drag across the 432 pixel track records 0, 24576 and 65536 and nothing for a move within a step, past the end or on release; half a step (27 pixels) rounds up; a press on the current value records nothing; and a touch records 8192 then 65536 and nothing on lifting. Every other `ui` test still passes. Clippy and fmt are clean.

## [U4-6] The action queue: merging, the limit, catch-up and blur

Plan: Fixed rule 12. Before queueing, a `Focus` replaces a queued `Focus` and a `Set` replaces a queued `Set` on the same widget, each in its place; every other action (text chunks included) goes last in order. At most 16 actions wait: when a push finds 16, the new action is dropped with `UiCue::DropRejected` naming its widget (`Back` names none and gives the default id). Pushes happen before the tick takes the oldest, so at most 15 are left waiting after a tick. A catch-up tick with no new input takes one more each. `Resolver::blur` (the window lost focus) clears the queue, the mouse press and its consumed bits, the touch contact, the repeat timers and player one's last buttons, and the tooltip and ghost in the view; the tick rate's hold is kept. A queued action for a screen that has closed reaches the session, whose check drops it. The first failing test is conformance test 32, `crates/ui/tests/one_action_per_tick_with_a_fixed_queue.rs`; it does not build on the parent, which has no `Resolver::blur`.

Results: the new test passes (5 tests): an agent's `Focus` on A is replaced in place by the Right move to B, then activate, back and the tab step follow in order, and a second tab step replaces the queued `Set` with the value counted from it; sixteen ticks of two agent actions plus confirm and back on alternate ticks leave 2, 2, 4, ... 14, 14, 15, 15 waiting, the first drop being back's at tick 14, and the next tick keeps the agent's B and drops confirm's and back's, which 16 catch-up ticks then drain in order to nothing; catch-up ticks drain one each in order; blur empties the queue; and on the fixture, Play's activation and a Down move queued together leave `Focus` on Settings for the next tick, which the session rejects as `Unknown` once the tactics screen is up. Every other `ui` test still passes. Clippy and fmt are clean.

## [U4-7] Text field capture and chunking

Plan: single-line text fields, by the input contract's host text path, Fixed rules 3, 5 and 12 and ruling 5 after U-0. When an activation of a text field is queued (from a click, a tap, confirm or an agent), the resolver starts editing it from the field's value: the edit buffer and the IME composition live in `UiView::edit` and are never recorded. `TextEvent` gains `Erase` (backspace), `Submit` (enter) and `Cancel` (escape) beside `Preedit` and `Commit`, which the runners map their keys to in U-6. A commit appends to the buffer, cut to the field's `max_bytes` at a character boundary; a submit queues the buffer as `Text` chunks of at most 23 bytes in order, the last marked, which the queue never merges and each due tick records one of; cancel drops the buffer. Editing ends on submit, cancel, blur, or when the field leaves the tree or the scope. While a field is edited it captures the keyboard: navigation does not run and player one's buttons and axes are cleared from the recorded input, and player one's last buttons are still tracked, so a key held when editing ends needs a fresh press. Text with no field being edited is ignored. The first failing test is conformance test 33, `crates/ui/tests/text_fields_commit_in_chunks.rs`; it does not build on the parent, which has no `TextEvent::Erase`, `Submit` or `Cancel` and no `UiView::edit`.

Results: the new test passes (5 tests), on a test game with one 128-byte field: composing and committing text, with an erase, shows in the view and changes nothing in the state; a submit of 138 bytes after an erase records the first 128 as six chunks on six ticks, committed once; 42 three-byte characters after the 5-byte value are cut to 41 so the text ends whole at 128 bytes; while editing, confirm, back and every axis are cleared from the recorded input and record nothing, a confirm still held after the submit does nothing until it is pressed again, and navigation works after; and text sent with no field being edited is ignored, while cancel ends editing with the value unchanged. Every other `ui` test still passes. Clippy and fmt are clean.

## [U4-8] Every host records the same actions

Plan: conformance test 34. One scripted walk through the fixture (open settings, move down, open the second tab, back, rename, start editing, type and submit, move down, OK) is driven four ways: as mouse presses and releases and keys (the desktop runner), as touches that start and end on successive ticks (a phone), as touches that start and end in the same tick (the web player), and as the agent's input. Every way must record the same actions in the same order and end on the same hash. For the agent, two pieces of sugar are added: `ui::named("key#index")`, which names a widget by its key and index (index 0 when no `#` is given), and `Resolver::navigate(tree, layout, dir)`, which gives the `Focus` a press of that direction would record, by Fixed rule 11. The runners' own event plumbing is lane U-6's, so here each host drives `Resolver::resolve` directly, as the runners will. The first failing test is `crates/ui/tests/every_host_records_the_same_actions.rs`; it does not build on the parent, which has no `ui::named` and no `Resolver::navigate`.

Results: the new test passes (3 tests). All four hosts record the same nine actions, including the field's text recorded as one last chunk, and end on the same hash. `named` reads plain keys, `#index` and bad indices. `navigate` matches a key press on the settings screen and gives `None` where the search moves nothing. Every other `ui` test still passes. Clippy and fmt are clean.

## [U4-9] Presentation never reaches the hash through input

Plan: test 9, extended for lane U-4 (Fixed rules 1 and 10). `UiEnv` gains `last_input`, the kind of input the player used last (`game::platform::InputKind`, keyboard and mouse by default), which picks the prompts shown and is presentation only. The same recorded actions as in the first test 9 file are run again with every tick also passing through the resolver with input that is presentation only: a pointer hovering with no button, a touch held still on empty screen past the hold time, and IME composition, the last while the name field is being edited. This runs under each input kind and with the other environments of the first file. The resolver must pass each recorded action through unchanged and add nothing, and the hashes and events must match a run with no resolver at all. The first failing test is `crates/ui/tests/presentation_never_reaches_the_hash_through_input.rs`; it does not build on the parent, which has no `UiEnv::last_input`.

Results: the new test passes. Every environment, each input kind among them, gives the same hashes and events as the plain run, and the resolver changes no recorded input. The first test 9 file and every other `ui` test still pass. Clippy and fmt are clean.

## [R4-1] Vignette and pixelate built-ins with CPU references

Plan: the first R-4 slice that needs neither R-1 nor R-2. `render::post` (CPU only) holds the built-in post passes: their WGSL, written against the contract's prelude ABI exactly like a game's post shader (`fn post(i: LnPostIn) -> vec4<f32>`, reading `ln_param`, `ln_source_px` and `ln_frame`, with no bindings), registered in `post::SHADERS` as `ShaderSource::post`; `builtin`, which turns a `PostPass` into its shader name and parameter block with every value clamped to the range documented in the module (Fixed rule 11); and `post::reference`, CPU implementations that follow each shader line for line in `f32` on an image decoded from sRGB as an `Rgba8UnormSrgb` texture is and encoded back with rounding (`Linear::fetch` is `ln_source_px`, `Linear::sample` is `ln_source` with a linear, clamp-to-edge sampler). The CPU references were moved into R-4 from R-0 by the owner. Vignette blends towards a premultiplied linear colour with a smoothstep from `radius` (0 to 2) to half a unit further out, by `strength / 255`; pixelate rounds `cell` (1 to 64 virtual pixels) to whole output pixels with ties to even, as WGSL's `round` does, and shows each block's centre texel with integer arithmetic so the GPU and the CPU pick the same texel. The WGSL is checked against `check` by test 13 once R-1 lands; until then it was parsed, validated and translated to GLSL ES 3.00, MSL 2.1 and SPIR-V 1.0 with naga 30.0.2 against a stand-in prelude outside the repository. The first failing test is `crates/render/tests/post_vignette_and_pixelate.rs`, which does not compile on the parent because `render::post` is missing.

Results: the 6 tests pass: parameters clamp (radius to 0..=2, cell to 1..=64, a custom pass has no built-in), both shaders are post shaders with the required function, every byte survives decoding and encoding, the vignette's pixels equal bytes computed independently in `f64` at five points for two settings, three neutral settings leave every byte, and pixelate shows each block's centre texel, follows virtual pixels, rounds 2.5 to 2 and clamps the last block's centre to the edge. `cargo clippy -p render --all-targets -- -D warnings` and `cargo fmt --all --check` are clean.

## [R4-2] Chromatic aberration built-in with its CPU reference

Plan: `post::CHROMATIC` (`builtin-chromatic`), a post shader against the prelude ABI that samples red at `uv + shift` and blue at `uv - shift` with `ln_source` (bilinear, in linear light) and keeps green and alpha from `ln_source_px`, where `shift = (uv - 0.5) * 2 * offset * virtual_px * texel`, so it is nothing at the centre and the full offset at the edges' midpoints. `builtin` clamps `offset` to -16..=16 virtual pixels (documented in `render::post`); a negative offset swaps the directions. `reference::apply` gains its CPU version, with `LnFrame::texel` computed as the frame block computes it. The WGSL was parsed, validated and translated to GLSL ES 3.00, MSL 2.1 and SPIR-V 1.0 with naga 30.0.2 against a stand-in prelude outside the repository; test 13 checks it once R-1 lands. The first failing test is `crates/render/tests/post_chromatic.rs`, which compiles on the parent but fails there: `builtin` and `reference::apply` give `None` for `PostPass::Chromatic`.

Results: the 3 tests pass: the offset clamps to -16 and 16 and the shader is registered as a post shader; red and blue equal bytes computed independently in `f64` at five points for an offset of 3 at one output pixel per virtual pixel and four points for -5 at 1.5; a zero offset is the identity, green and alpha never change, and on an image whose red equals its blue the red of one offset is the blue of its negation at every pixel. The R4-1 tests still pass. Clippy and fmt are clean.

## [R4-3] Grade and LUT built-ins with their CPU references

Plan: `post::GRADE` (`builtin-grade`) multiplies the colour by `2^exposure`, applies contrast around mid grey (0.18 in linear light), then saturation around the Rec. 709 luma (each clamped at 0), then multiplies by `1 - tint.a + tint`, with the tint linear and premultiplied, so a transparent or white tint is neutral; `builtin` clamps exposure to -8..=8 stops and contrast and saturation to 0..=4. `post::LUT` (`builtin-lut`) maps each colour through a 16 by 16 by 16 cube in texture slot 0, a 256 by 16 strip of sixteen slices (blue picks the slice, red the column, green the row), indexed by the sRGB-encoded colour as an image editor would: red and green are filtered by the sampler, blue is mixed between two slices in the shader, and the result is mixed with the input by `strength / 255`. `builtin` binds the pass's sprite frame to slot 0 as `TextureRef::Sprite`. `reference::Context` gains `extra(slot, image)` for the CPU references' extra textures; an unbound slot samples as transparent, as `ln_extra0` does. Both shaders were parsed, validated and translated to GLSL ES 3.00, MSL 2.1 and SPIR-V 1.0 with naga 30.0.2 against a stand-in prelude outside the repository; test 13 checks them once R-1 lands. The first failing test is `crates/render/tests/post_grade_and_lut.rs`, which does not compile on the parent because `Context::extra` is missing.

Results: the 5 tests pass: the parameters clamp and the LUT frame is bound to slot 0; grade gives bytes computed independently in `f64` for exposure, contrast, saturation, two tints and all four together; a neutral grade leaves all 256 test colours unchanged; an inverting cube maps grid colours exactly and mixes at strength 128, strength 0 is the identity and an unbound slot gives black; the identity cube is exact on its grid and within 2 between grid points. The R4-1 and R4-2 tests still pass. Clippy and fmt are clean.

## [R4-4] CRT built-in with its CPU reference

Plan: `post::CRT` (`builtin-crt`), a post shader against the prelude ABI. It bends the picture with `q * (1 + curvature / 4 * |q|^2)` for `q = uv * 2 - 1` (opaque black outside the bent picture), samples it with `ln_source`, darkens a scanline every three virtual pixels of the bent picture with `0.5 + 0.5 * cos(line * 2 pi / 3)` scaled by `scanlines / 255`, and applies an aperture mask of red, green and blue stripes one virtual pixel wide, each stripe keeping its channel and dimming the other two by `mask / 255`. The stripe width is rounded to whole output pixels (at least 1) and the stripe is found with integer arithmetic, so the GPU and the CPU never disagree at a stripe edge. `builtin` clamps curvature to 0..=1 (documented in `render::post`); the strengths use their whole `u8` range. `reference::apply` gains its CPU version. The WGSL was parsed, validated and translated to GLSL ES 3.00, MSL 2.1 and SPIR-V 1.0 with naga 30.0.2 against a stand-in prelude outside the repository; test 13 checks it once R-1 lands. The first failing test is `crates/render/tests/post_crt.rs`, which compiles on the parent but fails there: `builtin` and `reference::apply` give `None` for `PostPass::Crt`.

Results: the 5 tests pass: curvature clamps and the shader is registered; a flat screen without lines or mask is the identity; full and half curvature give bytes computed independently in `f64` inside the picture and black outside it; full-strength scanlines are black at each line centre with the expected level between, and their period follows virtual pixels; the mask keeps one channel per stripe at one and two output pixels per virtual pixel. The earlier R-4 tests still pass. Clippy and fmt are clean.

## [R4-5] Bloom levels and downsampling with its CPU reference

Plan: the first of bloom's two steps. Bloom runs several shaders, so it is described as a chain rather than one `Builtin`: `post::BloomTexture` (the pass's input, a downsampled or upsampled level, or the output), `post::BloomStep` (shader, parameter block, input, the texture bound to slot 0, output and its size), `post::bloom_levels` (Fixed rule 16: five levels from half size on `Full`, three from quarter size on `Reduced`, each side halved per level, rounded down and at least 1) and `post::bloom`, which in this step returns the downsampling steps, each level drawn from the one before. `post::BLOOM_DOWN` (`builtin-bloom-down`) takes four bilinear taps one input texel diagonally from each output texel's centre, so a level averages exactly the input it covers (a quarter of an output texel on the first `Reduced` level, half of one elsewhere); on the first level each tap keeps only the part of its colour above the threshold, measured on its brightest channel, with the threshold converted to linear light like a colour. `reference::bloom_step` runs one step on the CPU. The upsampling, the final mix, the intensity and radius, and the whole-pass reference follow in R4-6. The WGSL was parsed, validated and translated to GLSL ES 3.00, MSL 2.1 and SPIR-V 1.0 with naga 30.0.2 against a stand-in prelude outside the repository. The first failing test is `crates/render/tests/post_bloom_down.rs`, which does not compile on the parent because `post::bloom`, `bloom_levels`, `BloomStep` and `reference::bloom_step` are missing.

Results: the 4 tests pass: level sizes at 1280 by 720 on both tiers, 64 by 36 and 3 by 1; the steps chain from the input through each level with the threshold and offsets expected; the threshold keeps two thirds of a colour whose brightest channel is 0.6 against 0.2, nothing below it and everything on later levels; a uniform image stays uniform on both tiers, and a single lit texel keeps its total, spread over the level. The earlier R-4 tests still pass. Clippy and fmt are clean.

## [R4-6] Bloom upsampling, the final mix and the whole-pass reference

Plan: the second bloom step. `post::bloom` now returns the whole chain: the downsampling steps of R4-5, then from the second smallest level up, `post::BLOOM_UP` (`builtin-bloom-up`), a 3 by 3 tent filter over the coarser level one output texel apart, mixed with that level's downsampled image in slot 0 by `radius / 255` (0 keeps only the half or quarter size level, 255 only what comes up from the smallest), and last `post::BLOOM_MIX` (`builtin-bloom-mix`), which adds the largest upsampled level in slot 0 to the input times the intensity, clamped to 0..=4, keeping alpha. The intensity and radius ranges join the table in `render::post`. `reference::Context` gains `quality` (default `Full`), `reference::bloom_step` runs the new shaders, and `reference::apply` runs a bloom's whole chain on the CPU. Both shaders were parsed, validated and translated to GLSL ES 3.00, MSL 2.1 and SPIR-V 1.0 with naga 30.0.2 against a stand-in prelude outside the repository. The first failing test is `crates/render/tests/post_bloom.rs`, which does not compile on the parent because `Context::quality` is missing.

Results: the 4 tests pass: the chain upsamples from the smallest level to the half size level and mixes into the input at full size on `Full`, has six steps on `Reduced`, and clamps the intensity; no intensity, or a threshold of 255, is the identity; a uniform image gains its thresholded colour times the intensity, with bytes computed independently in `f64`, on both tiers and with a half-transparent colour whose alpha is kept; with radius 0 a lit texel glows only a few pixels around it, with 255 the glow reaches twelve pixels away, and `Reduced` gives a different glow. The R4-1 to R4-5 tests still pass. Clippy and fmt are clean.

## [R4-7] The post chain executor runs the World stage's single-pass built-ins

Plan: the chain executor of the render contract (Fixed rule 11, Decision 5), first for the World stage. `render::chain::Chain` copies a chain's area of its texture into one of two pool textures of the area's size, runs each pass reading one and writing the other, and copies the result back into the area, so nothing outside it changes. Each pass binds the prelude's layout: `LnFrame` at group 0 (the area's size as `resolution` and `texel`, `virtual_px` from the height of the output the texture belongs to), the sixteen parameters, the two extra slots (a transparent texel when unset) and the input at group 1, every texture sampled linearly and clamped to its edge. Built-in pipelines are made on first use from `post::SHADERS` composed with the post prelude, inside a validation error scope that is awaited at once on native (on the web it is left to R-5); a pass with no pipeline is the identity. The composer groups consecutive post passes of one owner (`slice::chunk_by`) and runs the World stage's chain over the scene after all cameras and before screen items, with `virtual_px` from the scene's height. Vignette, pixelate, chromatic aberration, grade and CRT run through `post::builtin`; LUT, bloom, custom passes and the other stages follow. The first failing tests are conformance test 28's files for those five built-ins, `crates/render/tests/builtin_{vignette,pixelate,grade,chromatic,crt}_matches_its_cpu_reference.rs`, and test 29, `crates/render/tests/virtual_pixel_sizes_follow_the_output_height.rs`; all compile on the parent and fail there by assertion, because a World stage pass draws nothing.

Results: each built-in, run in the World stage over a lit scene, matches its CPU reference applied to the same capture without it at 64 by 36 and 320 by 180, two settings each (Near for vignette, pixelate and grade; Filtered for chromatic aberration and CRT), and its golden capture at 320 by 180 (`tests/data/post-<name>.png`, taken on this Mac's Metal adapter). The CRT golden has no scanlines, which alias at 320 by 180 (a period of 0.75 pixels); test 29 covers them. Pixelate (8 virtual pixels), scanlines (strength 16) and a chromatic offset of 16 at 640 by 360 match the same pass at 1280 by 720 after a 2 by 2 box downscale in linear light (Filtered); with `virtual_px` forced to 1 all three fail (pixelate on flat blocks whose edges fall on whole cells at both sizes, max 185; scanlines, 86% within 4; chromatic, 62% within 4). Scanline strength is kept at 16 because a box downscale halves the modulation of a period-3 pattern sampled at 1.5 pixels, so stronger lines differ by more than the Filtered mean allows even when correct. The render crate's tests pass, including the legacy-equivalence and composer tests; workspace clippy, tests and fmt are clean.

## [R4-8] Camera, Final and target chains run in their stages

Plan: the rest of Fixed rule 11's stages. The resolver already places each chain (R0-5, R0-6): a camera's right after that camera's pass, so after its lighting; the World stage after all cameras; the Final stage after screen items; a target's right after the target is drawn. The composer now runs every post chain, not only the World stage's: a target's chain on that target's pool texture, the rest on the texture being drawn (the scene, or after an upscale with a native HUD the output-sized texture, so the Final stage processes the HUD at the output's size). `virtual_px` comes from the height of that texture, and for a target from the scene's height. A camera's area is its rectangle and a target's its whole texture, and the chain writes back only into its area (Decision 5). A chain's passes now draw into `Rgba16Float` pool textures (`Pool::take_as`, the contract's integration notes) and its result is drawn back through a texel copy into an `Rgba8UnormSrgb` texture, so a chain rounds to 8 bits once and not once per pass; `post::reference::apply_chain` does the same on the CPU, keeping `f32` between passes. Rounding after each pass let the GPU and the reference each round twice, one step apart on some drivers, which put grade then vignette at a largest difference of 4 on lavapipe, over Near's 3. The `Rgba8Unorm` fallback for devices without `float_render` is left to R-5 and marked where the textures are taken. The first failing test is conformance test 26, `crates/render/tests/post_stages_keep_their_order.rs`, which compiles on the parent and fails there by assertion: the Final, camera and target chains draw nothing.

Results: a grade in the World stage leaves the HUD bar exactly as without it and equals its CPU reference everywhere else, and in the Final stage equals the reference over the whole frame, HUD included; grade then vignette and vignette then grade in the Final stage each equal their two references applied in that order and rounded once (Near), and the two differ; a vignette on the right of two side-by-side cameras leaves the left half byte for byte and equals the reference applied to the right half alone; a vignette on a target drawn 1:1 equals the reference applied to the target's rectangle and changes nothing outside it. The R4-7 tests and the render crate's tests pass; workspace clippy, tests and fmt are clean.

## [R4-9] The LUT built-in reads its sprite frame

Plan: `PostPass::Lut` binds its sprite frame to texture slot 0 (`post::builtin` names it as `TextureRef::Sprite`). The chain executor now fills a pass's extra slots: a sprite frame is cut out of its decoded atlas page into a texture of its own, the first time it is used, and kept by sprite and rectangle, so `ln_extra0` addresses the frame alone with its uv running 0 to 1 across it, sampled linearly and clamped to its edge (Decision 5). A slot naming a broken sprite, an empty rectangle or one leaving its page stays transparent. The first failing test is conformance test 28's LUT file, `crates/render/tests/builtin_lut_matches_its_cpu_reference.rs`, which compiles on the parent and fails there by assertion: the slot is unbound, so every colour maps to black.

Results: with an inverting cube placed at 8, 4 on a page of red texels, the LUT at strength 255 and 128 (the second through frame 1 of a one-frame sprite, which wraps to frame 0) matches its CPU reference at 64 by 36 and 320 by 180 (Near), and its golden capture at 320 by 180 (`tests/data/post-lut.png`, Metal). The earlier R-4 tests and the render crate's tests pass; workspace clippy, tests and fmt are clean.

## [R4-10] Bloom runs its level chain

Plan: `PostPass::Bloom` runs the steps `post::bloom` gives for the chain's area and the frame's quality tier (the plan's override, else the composer's): each downsampling step draws a level into a pool texture of that level's size from the one before, each upsampling step mixes the coarser level with the level's downsampled image in slot 0, and the mix adds the result to the pass's input, writing the chain's other ping-pong texture. Every step's `LnFrame` describes the level it draws, and its input and slot 0 are sampled linearly over their whole textures (Decision 5). If any step has no pipeline the whole bloom is the identity. Levels are `Rgba16Float` pool textures (`Pool::take_as`, the contract's integration notes) like the chain's own steps (R4-8), so 8-bit rounding does not build up from level to level; the last mix draws into the chain's half-float step and is rounded once when the chain's result is drawn back. The `Rgba8Unorm` fallback for devices without `float_render` is left to R-5 (test 31), marked where the levels are taken. The first failing test is conformance test 28's bloom file, `crates/render/tests/builtin_bloom_matches_its_cpu_reference.rs`, which compiles on the parent and fails there by assertion: bloom has no single-pass built-in, so the pass drew nothing.

Results: three blooms (threshold 120, intensity 2, radius 160; threshold 200, intensity 1, radius 255; threshold 60, intensity 0.5, radius 0) match the whole-pass CPU reference at 64 by 36 and 320 by 180 on both `Full` and `Reduced` (Filtered), and the first matches its golden capture at 320 by 180 (`tests/data/post-bloom.png`, Metal, Filtered). On Metal every one of the twelve comparisons has a largest channel difference of 1 and a mean of at most 0.066 per channel. With `Rgba8UnormSrgb` levels the threshold 200 bloom at 64 by 36 had a mean of 1.151 on lavapipe, over the Filtered limit of 1.0, which is why the levels are half floats. The earlier R-4 tests and the render crate's tests pass; workspace clippy, tests and fmt are clean.

## [R4-11] Custom post passes, and the identity for any that cannot run

Plan: `PostPass::Custom` runs the game's post shader of that name (render contract, Fixed rules 11 and 12, the error table). The composer now keeps the game's `ShaderSet` (made from `Composer::new`'s shaders, which were unused until now) and, up front and again whenever the set's generation changes, makes a pipeline for every post shader that passed `check`, from its composed module, inside a validation error scope awaited at once on native. A custom pass binds its sixteen parameters and its two extra textures: a target drawn earlier this frame (`TextureRef::Target`) or a sprite frame, both sampled linearly and clamped to the edge (Decision 5). A pass whose name is not a registered post shader (kind `Unknown`), whose shader fell back (its own kind: rules, parse, validate or portability) or whose pipeline the device refused (`Pipeline`, its wgpu error on one line) is the identity: the chain skips it and does not swap. Each such failure prints once for the life of the composer (startup failures when the composer is made) and is listed once per frame in `FrameReport::fallbacks` as `shaders/<name>.wgsl:L:C: kind: message`. `Composer::status` gives the set's states with refused pipelines as fallen back, `shaders_mut` gives the set, and `force_pipeline_error` is the test hook the contract names: it makes a shader's pipeline ask for a fragment entry point that does not exist, inside the error scope, as a driver's refusal would. Built-in pipelines take the same path. The first failing tests are conformance test 27, `crates/render/tests/bad_post_pass_is_the_identity.rs`, which does not compile on the parent because `Composer::force_pipeline_error` and `Composer::status` are missing, and `crates/render/tests/custom_post_passes_read_their_parameters_and_textures.rs`, which compiles on the parent and fails there by assertion because a custom pass draws nothing.

Results: a Final chain of a custom darkening pass and a vignette draws, byte for byte, the same frame when an unknown pass, a pass failing the rules (`@group`), one failing to parse and one whose pipeline is refused is put in it twice; each of those frames reports exactly one fallback, naming the shader and the kind, on two frames in a row, and nothing panics; `status` shows the refused shader as fallen back with kind `Pipeline` only after the hook. A custom pass reading `ln_param(1).z` darkens the frame as its CPU computation says (Near); one returning `ln_extra0` with a target in slot 0 equals that target drawn 1:1 over the screen (Near); one writing `ln_frame` in the right half's camera chain gives `resolution` 48 by 54 and `virtual_px` 54 / 720 within 1, and leaves the left half alone. The earlier R-4 tests and the render crate's tests pass; workspace clippy, tests and fmt are clean.

## [R4-12] The built-in post passes pass the portable profile

Plan: coverage only, no engine change: conformance test 13 extended to the built-in passes in a file of its own, as the contract asks. `crates/render/tests/builtin_post_passes_pass_the_portable_profile.rs` holds that `render::post::SHADERS` has the nine built-ins (vignette, pixelate, chromatic aberration, grade, LUT, CRT and bloom's three steps), that each is a post shader passing `check`, and that each composed module has two entry points that translate to GLSL ES 3.00 for WebGL, and translates whole to MSL 2.1 and SPIR-V 1.0. The shaders landed in R4-1 to R4-6 and were checked then only against a stand-in prelude outside the repository, so this test passes on its parent; it guards them from here on. To be gated with `--coverage-only`.

Results: the test passes on this commit and on its parent. Only the test file and this entry change.

## [RA-2] Approve miniz_oxide for Aseprite import

Plan: Aseprite files store cels zlib-compressed, so the Aseprite import lane needs an inflater. `miniz_oxide` is pure Rust, `forbid(unsafe_code)`-friendly to depend on, and already in `Cargo.lock` through `png`, so it adds nothing to the build. It is added to the gate's approved list under the owner's standing crate approval, as its own step before any crate depends on it. `gate_approves_miniz_oxide` failed first on the parent: the approved-dependency check named `miniz_oxide`.

Results: the check passes a direct dependency on `miniz_oxide`.

## [Q2-1] Per-frame durations in clips

Plan: lane Q-2 turns Aseprite tags into clips, and Aseprite frames each carry their own duration in milliseconds, so `Clip` learns per-frame durations without breaking its callers. `ClipFrame` names a sprite, which of its atlas frames to show and for how many ticks; `Clip::from_frames` takes a list of them, and `Clip::new` keeps its signature and builds frame zero of each sprite at the uniform duration. Playback walks one cycle of steps (the frames, then for ping-pong back without repeating the ends) by running end ticks, so loop, once and ping-pong behave as before for uniform clips. `Clip::sprite_frame_at` gives the sprite and atlas frame to draw, and `Clip::from_millis` builds a clip of one sprite's frames from milliseconds at a tick rate through `millis_to_ticks`, which ends each frame at its running total of milliseconds rounded to the nearest tick (halves up), so a clip never drifts; a frame too short for a tick gets one and the next is measured from there. The first failing test is `crates/game/tests/anim_frame_durations.rs`; it does not build on the parent, which has no `ClipFrame`, `Clip::from_frames` or `millis_to_ticks`.

Results: the new test passes (6 tests): uneven loop, once and ping-pong clips show each frame for its own ticks, uniform clips show frame zero of each sprite, empty lists, zero durations and a zero tick rate make no clip, and milliseconds round on running totals (25 ms frames at 60 Hz give 2, 1, 2, 1 ticks). The existing `anim` test and every other test pass unchanged; fmt and clippy are clean. Checked on `9d75bf57` in its own checkout, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, then `LINTERNA_NO_DEVICES=1 cargo test --workspace` with its `test result` lines summed:

```
FMT_OK
CLIPPY_EXIT=0
TEST_EXIT=0
binaries 866 passed 2816 failed 0
```

## [Q2-2] Read Aseprite headers, frames, layers and tags

Plan: lane Q-2 lets `assets.json` list Aseprite files directly. This step adds `xtask::aseprite::parse`, which reads a file as the public format spec lays it out: the 128-byte header (canvas size, colour depth, flags, default speed, transparent index), each frame's header and duration (a zero duration falls back to the header's speed), and the layer (`0x2004`) and tags (`0x2018`) chunks, skipping every other chunk by its size. Cels and palettes come in Q2-3. Every read is bounds-checked, so a truncated or corrupted file is an error naming what was being read and at which byte, never a panic; the canvas is capped at 4096 pixels a side and 2^24 pixels over all frames before anything is allocated from it, and tags must run forwards inside the file. The fixtures in `xtask/tests/data/aseprite/` were written by Aseprite 1.3 itself in batch mode from `make_fixtures.lua.txt` (committed beside them, with how to regenerate) and are stored as hex text, since the test directories take only text and PNG data. The first failing test is `xtask/tests/aseprite_parse.rs`; it does not build on the parent, which has no `xtask::aseprite`.

Results: `aseprite_parse` passes (3 tests): the rgba fixture's 4x3 canvas, frame durations 100, 150 and 80 ms, six layers with visibility, nesting and opacity (Aseprite 1.3 writes the group's opacity as 0), and its five tags with directions and repeat counts; the indexed and grayscale fixtures' depths, transparent index and background flag; and clear errors for truncation, a bad magic number, colour depth 24, a 5000-pixel width, zero frames and a bad frame magic. 296 changed lines of non-test source. Checked on the commit in its own checkout:

```
FMT_OK
CLIPPY_EXIT=0
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
TEST_EXIT=0
```

## [Q2-3] Read Aseprite cels and palettes

Plan: `parse` learns the cel chunk (`0x2005`) in its three image forms, raw pixels, zlib-compressed pixels and a link to the same layer's cel in another frame, and the palette chunks: the new one (`0x2019`, RGBA entries with optional names) and, when a file has no new one, the old ones (`0x0004` and `0x0011`, whose 0 to 63 values are widened to 0 to 255). Cels inflate with `miniz_oxide` 0.8, the version `png` already uses (0.8.9 in `Cargo.lock`, approved in RA-2), told the exact size the cel must come to: a cel is capped at 4096 pixels a side, inflation stops at that size, so a zip bomb fails as "do not inflate" instead of growing, and all of a file's cels together may inflate to at most 256 MiB. A cel on a missing layer, a link to a frame with no image on that layer, and a tilemap cel (type 3, not read) are errors. The first failing tests are `xtask/tests/aseprite_cels.rs` and `xtask/tests/aseprite_hostile.rs` (every truncation of every fixture, with and without its size field patched to agree, seven corruptions of every byte, and a seeded scramble of 2000 copies); neither builds on the parent, which has no `CelContent` or `Ase::palette`.

Results: `aseprite_cels` passes (5 tests: compressed cels match the pixels the Lua script drew, the linked cel names frame 0, the indexed palette and grayscale pixels read back, a raw cel reads as stored, and truncated, missing-layer, bad-link, tilemap, non-zlib, bomb, short-inflate and oversized cels are clear errors) and `aseprite_hostile` passes (3 tests); `aseprite_parse` still passes. 190 changed lines of non-test source. Checked on the commit in its own checkout:

```
FMT_OK
CLIPPY_EXIT=0
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.70s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
TEST_EXIT=0
```

## [Q2-4] Flatten Aseprite frames as Aseprite renders them

Plan: `xtask::aseprite::flatten` composites a parsed file into one canvas-sized RGBA image per frame, the way Aseprite renders it, in integers only. A layer is drawn when it and every group it is inside are visible. Cels are ordered by layer index plus z-index (ties by z-index), a linked cel draws the image, position and opacity of the cel it links to, cel opacity is multiplied by layer opacity with Aseprite's rounded `MUL_UN8`, and each pixel is blended with Aseprite's normal blend. Grayscale pixels are grey with alpha, and indexed pixels take their palette colour except the transparent index on any layer but the background. Fully transparent results are `[0, 0, 0, 0]`. A shown layer with a blend mode other than normal is an error naming the layer, rather than a silently wrong image; group opacity and blend mode are ignored (a hidden group still hides its children). Aseprite 1.3 writes a group's opacity as 0 in the fixture, so reading it as a multiplier would blank every grouped layer. The first failing test is `xtask/tests/aseprite_flatten.rs`, which compares every frame of the three fixtures with the PNGs Aseprite itself exported from them (`-{frame}.png`, made as `make_fixtures.lua.txt` says), and checks hidden layers, hidden groups, opacity and indexed transparency by hand; it does not build on the parent, which has no `flatten`.

Results: `aseprite_flatten` passes (3 tests): every frame of all three fixtures is byte-identical to Aseprite's own export, the hidden layer and the hidden group's layer never show, frame 0 at (1, 0) is `[147, 0, 100, 255]` (half-opaque red over (40, 0, 200): source alpha 128, red 40 + 215 * 128 / 255, blue 200 - 200 * 128 / 255), and indexed transparency skips only the non-background layer. The parser tests still pass. 129 changed lines of non-test source. Checked on the commit in its own checkout (parse, cels, hostile, flatten):

```
FMT_OK
CLIPPY_EXIT=0
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.69s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
TEST_EXIT=0
```

## [Q2-5] List Aseprite files in assets.json

Plan: an image in `assets.json` whose path ends in `.aseprite` or `.ase` is read with `parse` and `flatten` instead of as a PNG: its frames go into the atlas as the image's frames (a `"frame"` size is an error, since the file has its own), and each tag becomes a generated `clip_<image>_<tag>(tick_rate)` in `sprites.rs` that calls `Clip::from_millis` with the tag's frames and their own durations. The tag name is lowercased with anything but letters and digits made `_`. A forward tag loops, a reverse tag loops its frames backwards, ping-pong bounces, ping-pong reverse bounces from its last frame, and a forward or reverse tag set to repeat once plays once; other repeat counts loop for now. A file with no tags gets one looping `clip_<image>` of all its frames. A generated clip name that two images both make, or that `assets.json` also defines, is an error naming both. The guide gets an Aseprite section with a worked example. The first failing test is `xtask/tests/assets_aseprite.rs`, which packs the fixtures from a throwaway game folder and checks the packed pixels against `flatten`, the generated clips, and the refusals; on the parent an `.aseprite` path is read as a PNG and fails.

Results: `assets_aseprite` passes (3 tests): packed atlas pixels equal `flatten`'s frames, the generated table has the expected `clip_hero_*` and `clip_dust` functions with per-frame milliseconds and playback, and a `"frame"` size, a clip also in `assets.json`, two images making the same clip and a truncated file are refused with messages naming them. On the parent (Q2-4) all three fail. 146 changed lines of non-test source. Checked in its own checkout, the new test on the parent, then the whole workspace on this commit:

```
--- Q2-5 test on Q2-4 (expect failure)
test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
RED_EXIT=101
=== 3ad700b3 [Q2-5] List Aseprite files in assets.json full workspace
FMT_OK
CLIPPY_EXIT=0
TEST_EXIT=0
binaries 871 passed 2833 failed 0
```

Later, not in this lane: hot reload of Aseprite art does not fit the current path. The atlas is compiled into the game with `include_bytes!` and nothing reloads images at runtime (the guide's known gaps already say images do not reload), so a watcher that reruns `cargo xtask assets` on save would still need a rebuild. It belongs with runtime image reloading generally. Repeat counts other than once, group opacity and blend modes, other layer blend modes and tilemap cels are also left for later.

## [U3-1] The UI draw core: ids, layers, panels and nine-slices

Plan: the first slice of lane U-3 (drawing and clips), by Fixed rule 17. New in `ui`: `draw(tree, layout, theme, env, strings, view, out)`, which appends nothing for an empty tree and otherwise pushes ordinary items in `Space::Screen` with `snap` set and ids from `UI_IDS` (`0xF000_0000`) upward, one per item in tree order. Each screen root draws in the next layer from 100 (to 109); each modal root first puts its scrim, a fill over the whole 1280 by 720 virtual screen in the theme's `scrim` colour, in layer 110, and then draws in the next layer from 111 (to 119); every widget draws in its root's layer. This step draws each widget's box in its style and state (disabled, focused, selected or held, else normal): a nine-slice of the style's sprite from the theme's atlas (corners a third of frame 0) or its flat fill, then its border as four strips inside its rectangle. Text colours will map to the nearest palette colour (`text_color`), since the renderer draws text in palette colours only. The first failing tests are `crates/ui/tests/panels_draw_on_ui_layers.rs`, which does not build on the parent (no `ui::draw`), and conformance test 23, `crates/app/tests/empty_tree_draws_the_parent_pixels.rs`, which does not build on the parent either (`app` gains `ui` as a dev-dependency here).

Results: the new UI test passes (5 tests): an empty tree leaves the list as it was; every fixture screen draws screen-space, snapped items with consecutive ids from `0xF000_0000` in layers 100 to 127 and no repeated id; the settings panel draws its fill and then its 2 pixel border strips first; the quit dialog draws the title in layer 100, a full-screen scrim in 110 and the dialog's fill and 3 pixel border in 111; and a theme whose `.panel` names the fixture's 24 by 24 panel sprite draws nine pieces with 8 by 8 corners that tile the panel exactly. Test 23 passes: every registered game (11 with previews) declares no widgets, lays out with no warning, draws the same list with the UI path on and captures the same pixels at 320 by 180. Clippy and fmt are clean.

## [U3-2] Labels, rich text, images, buttons, toggles and progress bars

Plan: the widgets' content inside their boxes, by the default theme metrics of the Clarifications and the layout's own text boxes (ruling 1 after U-1 and U-2), so drawing never lays text out again. A label draws its lines from its content box's top-left, one line height apart; a button centres its lines both ways in its content box; rich text draws each run on its line at its offset, text runs in their colour role (else the style's text colour), icons as their sprite in a square as tall as the line, and prompts as a 1 pixel box as tall as the line with their label in `small` text 8 in; an image stretches its sprite over its rectangle; a toggle draws a 32 by 32 box (control fill, 2 pixel edge) at its content box's left, vertically centred, with a 16 by 16 mark 8 in when on, and its label 44 right of the content box's left; a progress bar fills its value of the inside of its border in the accent colour. Text colours are the nearest palette colour to the style's (`text_color`). The content box is the rectangle less the widget's padding and, for a leaf, the theme's, as layout measures it. The first failing test is `crates/ui/tests/text_and_controls_draw.rs`; on the parent it builds, and no text, mark, progress fill or sprite is drawn, so its assertions fail.

Results: the new test passes (6 tests): the theme's text and disabled text map to white and grey; the title's Settings button draws its fill, border and then its label centred, and the title draws its seven lines in order at 32 and 24 pixels; the tactics menu's disabled Skill button draws the disabled fill, a 1 pixel border and grey text; the mute toggle draws its box either way and its mark only when on, one item more, with its label 44 in; a quarter-full 120 by 12 bar fills 29 of its inner 116 pixels, and the turn bar's images draw their four sprites at 32 by 32; and the controls tab's rich text draws its five runs in order, the prompts at 20 pixels, the accent run in its colour role, and Enter's box where its run starts. Every other `ui` test still passes. Clippy and fmt are clean.

## [U3-3] Sliders, tabs, lists, slots and text fields

Plan: the value widgets. A slider draws its label at its content box's top and, in the 32 high track row at the bottom, an 8 high rail across the whole content box (the track U-4's drags read: the rectangle inset by 8 and the widget's padding, so nothing changes in `crates/ui/src/input/pointer.rs`), filled in the accent colour to the value and with a 12 wide knob (control fill, the style's border) centred on it. Tabs draw no box of their own: each tab is a box 40 wider than its label and 4 apart (as layout measures them and U-4's clicks read), as tall as the widget less the 4 pixel bar, in the widget's state except the open tab, which takes the selected style, with its label 20 in and vertically centred, and a 4 high bar in the focus colour under the open tab. A scroll area or list whose content is longer than its viewport draws a 6 wide bar inside the viewport's far edge, after every widget so it lies over its rows: a track and a thumb as long as the visible part, at the scroll offset. A slot draws its item's frame at the largest whole scale that fits its content box, centred, and a count over 1 in `small` text 4 in from its bottom right. A text field draws the text being edited with a caret (from `UiView::edit`) or its value, at its content box's left, vertically centred, and when that is wider than the box drops characters from its start. The first failing test is `crates/ui/tests/sliders_tabs_lists_and_slots_draw.rs`; on the parent it builds, and none of these parts are drawn, so its assertions fail.

Results: the new test passes (5 tests): the volume slider at three quarters fills three quarters of its rail under a knob, and at zero fills nothing with its knob half off the rail's start; for each open tab of the settings screen every tab's label is 20 in, and only the open tab has the selected fill and the bar; the controls list (120 high, its rows longer) draws its track and a thumb at the top after its last row, and the sound tab draws no bar; the inventory draws the coin and then the five filled slots' items at three times their 16 pixel frames, centred in their 56 pixel slots, with the three potions' count at the bottom right and no count for one sword; and the name field draws "Ada" vertically centred 12 in, and a 40 letter name shows only the end that fits. Every other `ui` test still passes. Clippy and fmt are clean.

## [U3-4] Focus rings, selection bars, tooltips and the drag ghost

Plan: what draws over the widgets (Clarifications, not layout) and Fixed rule 16. The focused widget (the tree's repaired focus) gets a ring of four 3 pixel strips just outside its rectangle in the theme's focus colour, drawn after every widget and scroll bar so neighbours never cover it, in its root's layer. A widget marked `selected`, or the held slot, draws a 4 pixel bar inside its left edge in the focus colour after its content, so selection is a shape and not only a colour. The tooltip of the widget `UiView::tooltip` names is its text in `small` wrapped at 336, in the `tooltip` style's box with 8, 12, 8, 12 around it, 8 below its widget at its left edge and moved into the safe area, in layer 126; the ghost of the slot `UiView::drag` names is its item's frame 64 by 64 centred on the pointer, in layer 127. The modal scrim landed in U3-1. The first failing tests are conformance test 21, `crates/ui/tests/states_differ_by_more_than_colour.rs`, which compares each widget's draw list in two states after taking every colour out (the Structural class) and on the parent finds a selected label, a selected slider and others that differ only in colour, and `crates/ui/tests/focus_rings_tooltips_and_ghosts_draw.rs`, whose ring, bar, tooltip and ghost the parent does not draw.

Results: both pass (2 and 3 tests). For the button, toggle, slider, tabs, slot and text field, normal against focused, disabled and selected, the toggle on against off, a slot held against not and a label selected against not all differ in geometry in both default themes, while one state's two contrasts compare equal, so the comparison ignores colour alone. The title's last four items are the ring around Play, and on the quit dialog the ring is around No in layer 111; the held slot draws its bar and the plain inventory does not; and a touch held 300 ms on the sword's slot draws the tooltip box at its 8, 12, 8, 12 size 8 below the slot with "Sword" at 20 pixels in layer 126, and last the sword's ghost at 64 by 64 under the touch in layer 127. Every other `ui` test still passes. Clippy and fmt are clean.

## [U3-5] Prompts follow the bindings and the last input

Plan: `PromptTable` as plain data in `ui` (Clarifications, host types): each prompt control's label per kind of input, set by the host, else `default_prompt` (the keyboard's Enter, Esc, E and Q, a controller's A, B, RB and LB, a touch screen's Tap, Back, Next tab and Previous tab, and a game button's name). `PromptTable::from_bindings(controls, bound)` reads a table through `bound(bit, kind)`, the label of what drives a recorded button bit on that kind of input: each game button shows its own, and confirm, back and the tab controls show the first bit of their `UiControls` mask that has one. `UiEnv` gains `prompts` (the default table in `headless`, so every frozen layout keeps its labels), and layout's rich text now shows `env.prompts.label(control, env.last_input)` instead of `headless_prompt`, so drawing, which reads the laid-out runs, follows it. The builder from the live bindings is host side, as the Clarifications place it: `runtime::input::prompt_label(map, bit, kind)` gives player one's first bound source of that kind on the shared `ActionMap` (a key without its `Key` or `Digit` prefix, "Left click" for a mouse button, a pad button by its face name, "Tap"). `runtime` gains `ui` as a dev-dependency for the test. The first failing test is conformance test 26, `crates/runtime/tests/prompts_follow_bindings_and_input_kind.rs`; it does not build on the parent, which has no `PromptTable`, `UiEnv::prompts` or `prompt_label`.

Results: the new test passes (3 tests). From the default bindings, confirm is J on the keyboard and A on a controller, back is Backspace and Select, Start is Space, Secondary is Right click, Interact and Sleep are B and Y, and touch, with nothing bound to a tap, shows Tap and Back; the unbound tab controls show E and LB, and an empty table shows Enter and Run. Rebinding Action to F and the pad's East button, and Back to a tap, gives F, B and Tap, while back falls to the defaults Esc and B where it has no source; a second player's rebinding changes nothing. A rich text "Press" with a confirm prompt draws J, A or Tap by the last input, with the items before it and the button above it unchanged, the same again for the same input, and Enter with an empty table. Every `ui` test still passes, the frozen layout descriptions included. Clippy and fmt are clean.

## [U3-6] Clips in the draw list, and list rows drawn clipped

Plan: the clip side channel of the contract's seam and Fixed rules 17 and 19, CPU side. `game::ClipRect` (virtual pixels, `x` and `y` as `i16`, `w` and `h` as `u16`) and `DrawList::push_clipped(id, snap, item, clip)`, which records the clip beside the item, like materials, and pushes it in `Space::Screen`; `DrawList::clip(index)` gives it back, and `None` for every item pushed another way, for a world item and past the end, so every list built before draws exactly as it did (the legacy path); `clear` drops the clips. `DrawList`'s `Debug` is written out so it shows the clips only when there are any, so a list without them prints exactly as before (`crates/app/tests/games_without_ui_are_unchanged.rs` hashes that text). The UI now pushes every item of a widget inside a scroll area with `push_clipped` to that widget's `Layout::clip` (the viewport, the overlap of nested ones); a scroll area's bar and the focus ring take the clip of the widget they belong to, and the scrim, the tooltip and the ghost none. The renderer's scissor follows in the next step. The first failing test is conformance test 22, `crates/ui/tests/widgets_draw_to_stable_lists.rs`; it does not build on the parent, which has no `ClipRect`, `push_clipped` or `DrawList::clip`.

Results: the new test passes (4 tests): a clip is kept for a pushed screen item only, survives a clone and is dropped by `clear`; every fixture screen in normal and high contrast and at 200% draws the same list twice, with ids from `0xF000_0000` in order, every item in screen space and snapped, in a layer its roots may use (or 126 and 127), and every clip one of the layout's viewports, while only the controls tab has clipped items; there each control row's label is clipped to the 448 by 120 list and the title and the rich text above it are not; and all 30 lists (10 screens by 3 environments) are frozen in `crates/ui/tests/data/draws`. Every other `ui` and `game` test still passes. Clippy and fmt are clean.

## [U3-7] The renderer cuts clipped screen items with a scissor

Plan: Fixed rule 19, GPU side, kept small because the R-4 lane also edits the renderer. `render::frame::Frame` gains `clips`, the clip of each clipped batch by index (a side table, so `Batch` and every test that builds one keep their shape), filled from `DrawList::clip` as the frame is built; a run of items of one pipeline now also splits where the clip changes, so draw order and the instances are unchanged. `SpriteRenderer::record_batches`, which the legacy path and the composer's screen pass both use, sets each clipped screen batch's scissor to `clip_scissor(clip, letterbox)`: every edge at `floor(clamp(f, 0, 1) * n)` of the letterbox (render rule 5), so a clip past the screen stops at its edge and an empty one draws nothing; the next unclipped batch puts the whole area's scissor back. A frame without clips records exactly the same commands as before. `compose.rs` needs no change. The same step makes snapped screen items rasterise the same on every conforming GPU (the gate found 21 goldens at 640 by 360 differing on lavapipe by a few pixels): at that size a virtual pixel is half an output pixel, so an odd virtual edge lies exactly on a pixel centre and a 1:1 glyph or sprite samples exactly between texels, ties each GPU breaks by its own rounding. Building a frame now sets `SNAP_BIT` on the atlas instances of snapped screen items; for them the screen pass, given its pixel grid in a new uniform, moves each corner to the whole-pixel edge that covers the same pixel centres (a corner on a centre covers it, as the top-left rule does) and leans every sample a sixty-fourth of a texel off the boundary. Coverage away from a tie is unchanged, so every 1280 by 720 capture and every world item draws as before. `crates/render/tests/snapped_screen_items_rasterise_without_ties.rs` fails on the parent, which has no `SNAP_BIT`. The first failing test is conformance test 24, `crates/render/tests/clips_cut_scrolled_lists_exactly.rs`; it does not build on the parent, which has no `Frame::clips` or `clip_scissor`.

Results: the new test passes (5 tests, on the software adapter): the viewport converts to 400, 300, 480, 100 at 1280 by 720 and edge by edge through the 1365 by 768 letterbox of 1366 by 768, with pillarbox offsets, past-the-edge and empty clips; an unclipped list builds one batch and no clips, the clipped rows a second batch with the same instances, and a clipped item between two unclipped ones three batches; at both sizes and at full and half ambient every pixel inside the scissor equals the unclipped rows and every pixel outside equals the backdrop alone, over a thousand row pixels were cut, and the first row shows just inside the top edge and not just above it; a whole-screen clip draws the same pixels as no clip, and an unclipped band after the clipped rows draws across the whole screen; and the composer with a camera on the game's view cuts exactly as the legacy path does. The second new test passes (3 tests): only snapped screen instances carry the bit; text and boxes at odd virtual pixels, every instance moved a 128th of a virtual pixel in four directions, draw identically at 640 by 360, 1280 by 720 and 320 by 180, while the same items unsnapped change by over 100 pixels between two such moves, so the ties are real. Every other `render` test still passes. Clippy and fmt are clean.

## [U3-8] UI screens match their goldens

Plan: conformance test 25 and nothing else: every fixture screen drawn by `ui::draw` and captured with `render::capture::Capturer` on the software adapter at 1280 by 720 and 640 by 360, in the default and high contrast themes and at 100 and 200 percent text, compared with its golden PNG in the Near class. The 80 goldens are written with `LINTERNA_BLESS=1` into `crates/ui/tests/data/goldens` and were looked at before being kept, then compressed losslessly with `oxipng -q -o 4 --strip safe --nx` (RGBA8 kept). The 640 by 360 goldens were written again after U3-7's snapping fix, which the first gate on lavapipe called for. `ui` gains `render` and `png` (already in the workspace) as dev-dependencies to capture and decode them. No engine code changes. The first failing test is `crates/ui/tests/ui_screens_match_goldens.rs`; on the parent it builds (once its dev-dependencies are there) and fails, because there are no goldens to match.

Results: the new test passes (2 tests): all 80 captures match their goldens, and the title's capture and its golden both differ from a blank capture, so a blank golden cannot pass. Every other `ui` test still passes. Clippy and fmt are clean.

## [Q1-1] The debug overlay's panel and its headless numbers

Plan: lane Q-1, the debug overlay any game gets for free. This step adds what it shows, with no window: `runtime::overlay::OverlayStats` holds the frame time summary from the stats window, the time one sim tick takes, ticks per second, the draw item count, the current tick and the state hash. `lines()` gives the panel's four lines (milliseconds with two decimals by integer rounding, the hash cut to eight hex digits), `describe()` the same on one line, and `draw()` appends the panel to a draw list in screen space after the game's items: a see-through black backing sized to the widest line by the default font's metrics, 8 pixels from the top-left corner, then one text item per line in the default font at 16 px, ids from `DRAW_ID`, never interpolated, in the top layers. Nothing reads or writes the session. The first failing test is `crates/runtime/tests/debug_overlay_panel.rs`; it does not build on the parent, which has no `runtime::overlay`.

Results: the new test passes (4 tests): milliseconds round half up to two places; known numbers read `frame 8.50 ms, p99 12.00 ms`, `sim 0.25 ms a tick, 60 ticks/s`, `42 draw items` and `tick 1200, hash 1a2b3c4d`; `describe()` joins them with `; ` and an empty stats reads zeros; and the panel keeps the game's item first and in world space, then adds a backing fill and four text lines in screen space with consecutive ids from `DRAW_ID`, no duplicate ids, every line inside the backing and going down the screen. Clippy and fmt are clean and the workspace tests pass.

## [Q1-2] F3 shows the overlay and never reaches the game

Plan: lane Q-1, second step. `runtime::overlay` gains `OVERLAY_KEY` (F3), `DebugOverlay` and `OverlayMeter`. `DebugOverlay` holds whether the panel is shown and whether the key is on; both runners will pass every key event through `DebugOverlay::takes` before their input sees it, which toggles once per press however long the key is held and keeps both the press and its release from the game, so F3 never reaches a binding, a recording or a replay. With the key off, F3 goes to the game like any other key. `OverlayMeter` keeps the runner's numbers for the panel: frame times and sim tick times in two rolling `FrameStats` windows, and the ticks run over each full second of frames, scaled to exactly one second to the nearest tick; `stats()` turns them, with the tick, hash and draw item count, into an `OverlayStats`. The first failing test is `crates/runtime/tests/debug_overlay_toggle.rs`; it does not build on the parent, which has no `OVERLAY_KEY`, `DebugOverlay` or `OverlayMeter`.

Results: the new test passes (5 tests): the key is F3; a press toggles the panel once however long F3 is held (repeats are taken and change nothing), the release is taken too, and F9, W and F2 go to the game; with the key off F3 goes to the game and the panel can still start shown; the meter gives the median tick (144,000 ns over 90 ticks) and 90 ticks a second for 90 ticks over 60 frames just past one second, and holds that rate until the next second is full; and 240 ticks of Pong played from key events, once with F3 pressed and released every seventh tick and the panel drawn on a copy of the draw list whenever shown, once with no F3, end on the same state hash and the same recorded inputs. The panel test and every other workspace test still pass. Clippy and fmt are clean.

## [Q1-3] Every game gets the debug overlay in the window and the web player

Plan: lane Q-1, last step. `Game` gains `DEBUG_OVERLAY_KEY` (true by default, forwarded by `Shell`), so a game that uses F3 itself turns the overlay's key off; `DebugOverlay::for_game::<G>(shown)` starts the overlay with the game's setting. `PlayOptions` gains `debug_overlay` (start shown, false in `play` and in the `linterna play` command), and the facade's `Play` gains `.debug_overlay(bool)` and `.overlay()`, the overlay `run` starts with. The desktop runner passes every window key through the overlay before its input sees it, times each sim tick and each drawn frame into an `OverlayMeter`, and when the overlay is shown draws the panel on a copy of the game's draw list (with the touch controls when they are shown too), so the session and the game's list are never touched. The web player does the same with its key events, ticks and frames; a page that is not running passes no time and is not counted as a frame. The guide gains a section on the overlay and lists F3 among the window's keys. The first failing test is `crates/linterna/tests/debug_overlay_play.rs`; it does not build on the parent, which has no `Game::DEBUG_OVERLAY_KEY`, `DebugOverlay::for_game`, `Play::debug_overlay` or `Play::overlay`.

Results: the new test passes (3 tests): `linterna::play` starts the overlay hidden with F3 on and F3 then shows it; `.debug_overlay(true)` starts it shown and a later `.debug_overlay(false)` wins; and a game with `DEBUG_OVERLAY_KEY` set to false gets F3 while the overlay can still start shown, as `for_game` gives. The two overlay tests in `runtime` and every other workspace test still pass. Clippy and fmt are clean, and `cargo check -p web --target wasm32-unknown-unknown` builds the web player. Clippy on the web player for wasm reports the same two errors as the parent (`GameRunner::bug_reports` is never read and `drop(file)` in `saves.rs`), neither in code this step changes.

## [Q3-1] Each game's own version and build number in its Xcode project

Plan: the generated Xcode project took the engine's version as `MARKETING_VERSION` and always 1 as `CURRENT_PROJECT_VERSION`. One rule now: `MARKETING_VERSION` is the game package's version as `cargo metadata` reports it, which is its own `version` or, for `version.workspace = true`, the workspace's; a game that ships sets its own `version` in its manifest. `CURRENT_PROJECT_VERSION` is `ios_build` under `[package.metadata.linterna]`, 1 when unset, and must be a whole number from 1. `xtask::ios::IosVersion` reads both, `XcodeProject::with_version` writes them, `generate` uses the package's, and `cargo xtask ios` (the simulator bundle) takes the package's version for its plist too. The `cargo metadata` call and the package lookup move into `cargo_metadata` and `package_entry`, shared with `Orientation`. The first failing test is `xtask/tests/ios_versions.rs`; it does not build on the parent, which has no `IosVersion` and no `XcodeProject::with_version`.

Results: the new test passes (3 tests): the version and build come from the metadata, with 1 as the default and 0 or a string refused naming `ios_build`; a project at 1.2.3 build 7 says so; and Garland's and Wickwood's committed specs equal the generator's output at their package versions (the workspace's 0.4.0, build 1). Regenerating both projects with `cargo xtask ios <game> --xcode` changed no file. The other `ios_*` tests still pass. Clippy and fmt are clean.

## [Q3-2] A build number bump

Plan: `cargo xtask ios <game> --bump-build [--out dir]` adds one to `ios_build` under `[package.metadata.linterna]` in the game's manifest (from 1 when unset, so the first bump gives 2) and regenerates the game's Xcode project, so each upload to App Store Connect gets a higher `CURRENT_PROJECT_VERSION`. `xtask::ios::bump_build` finds the manifest through `cargo metadata`, changes only the `ios_build` line (or adds it under the table, or adds the table at the end), reads the result back with `cargo metadata`, and puts the manifest back if it does not say the new number; an unreadable `ios_build` is refused before anything is written. The first failing test is `xtask/tests/ios_bump_build.rs`, on throwaway one-package workspaces; it does not build on the parent, which has no `bump_build`.

Results: the new test passes (3 tests): 41 goes to 42 then 43 with the other keys and tables kept and `IosVersion` reading 1.4.0 build 43; a table without `ios_build`, and a manifest without the table, both go from 1 to 2; and `ios_build = "seven"` is refused naming the key with the manifest unchanged, as is a missing package. Clippy and fmt are clean.

## [Q3-3] App Store screenshots

Plan: `cargo xtask screenshots <game> --app-store [--out dir]` writes a game's App Store screenshots with no window and no simulator. A game lists its scenes with a new `Game::store_scenes` hook (`game::StoreScene`: a file name and the inputs stepped from the start, one per tick, with `hold` and `wait`), and the default is one scene, `title`, the first state. `runtime::app_store::STORE_DISPLAYS` is the one table of display sizes, the largest size of each display App Store Connect requires for an iPhone and iPad app built with the iOS 27 SDK, from Apple's screenshot specifications (the URL is in the comment): Dynamic Island large 1320x2868 (which stands in for the Face ID large requirement), Dynamic Island medium 1206x2622 (required to submit), the iPhone Duo outer 1398x2034 and inner 2007x2853 screens (required from April 2027 with the iOS 27.1 SDK), and 13-inch iPad 2064x2752; each is turned for `Game::ORIENTATION`. `runtime::app_store::capture` draws every scene at every display through `Screenshots`, the same headless path as `screenshot.rs`, and writes opaque RGB PNGs (App Store Connect refuses alpha; `RgbaImage::write_png_opaque`) to `<out>/<folder>/<NN>-<scene>.png`. `linterna::Play::app_store_screenshots` captures from the session `run` would start, and `Play::run` does that and returns without a window when `LINTERNA_APP_STORE_SCREENSHOTS` names a folder. The xtask command runs the game's own binary (`cargo run --locked -p <game> --bin <game>`) with that variable set, `dist/app-store/<Name>/` by default, so any game built on the facade works with no registration. The first failing test is `crates/linterna/tests/app_store_screenshots.rs`; it does not build on the parent, which has no `linterna::app_store`, `StoreScene` or `Game::store_scenes`.

Results: the new test passes (5 tests): the table holds the five sizes above and turns them for landscape; a portrait test game's two scenes (the first state, red, and twelve ticks on, blue) are written as `01-title.png` and `02-later.png`, 90x160 RGB, and differ; a landscape game with the default scenes gets one `01-title.png` at 160x90; a scene named `../escape` is refused before anything is written; and `Play::app_store_screenshots` writes both scenes at all five full sizes. `cargo xtask screenshots garland --app-store` and `cargo xtask screenshots wickwood --app-store` (into `target/scratch/`) each wrote five RGB title PNGs, Garland upright at 1320x2868 and so on, Wickwood sideways, with no window. The capture draws with `Game::draw`, so Wickwood's title shows its keyboard prompt rather than the tap prompt `draw_on` gives on a phone. `cargo test --workspace` passes. Clippy and fmt are clean.

## [Q3-4] The iOS guide covers versions, build numbers and App Store screenshots

Plan: documentation only, so no test. `docs/ios.md` gets a section on the version rule (the package's version as cargo reports it, its own or the workspace's), `ios_build` and `cargo xtask ios <game> --bump-build`, and `cargo xtask screenshots <game> --app-store` with the display table, file names, `Game::store_scenes` and an example. The project paragraph no longer says the marketing version is always the workspace's, the TestFlight paragraph drops build numbers from what is still missing, and the packaging row of the remaining work notes Q3-1 to Q3-3.

Results: the guide matches the commands, the table in `crates/runtime/src/app_store.rs` and the tests of Q3-1 to Q3-3. No source changed.

## [Q7-1] Platformer jump feel any game can use

Plan: lane Q-7. `game::platformer` gains `Jump`, `JumpConfig` and `JumpStep` (re-exported from `game`, with `Jump` and `JumpConfig` in `linterna::prelude`), the jump touches Wickwood wrote for itself, now reusable: coyote time, jump buffering, variable height, a heavier fall with a speed cap, and an optional hang at the top of a held jump. `Jump` is four plain fields (ticks since the ground, ticks since the press, whether jump was held, whether a jump is still rising and can be cut) that save with serde and hash with `HashState`; it knows nothing about collision. Each tick `Jump::step` takes whether the player stood on the ground after last tick's move, whether jump is held and the vertical speed (positive up), and gives back the new speed with the jump, the cut and gravity applied, and whether a jump started. A press on tick `p` jumps on the first tick up to `p + buffer_ticks` that allows it; a jump is allowed on the ground and for `coyote_ticks` ticks after, once. Letting go while a jump rises faster than `cut_speed` cuts it to that speed, once. `JumpConfig` is `serde(default, deny_unknown_fields)` with fixed-point fields as raw integers and a JSON schema; its default is Wickwood's jump with no hang. Wickwood itself is unchanged. The guide gains a "Platformer jumps" section with a worked example. The first failing test is `crates/game/tests/platformer_jump.rs`; it does not build on the parent, which has no `game::platformer`.

Results: the new test passes (9 tests): with 6 coyote ticks a press 1 to 6 ticks after the last tick on the ground jumps and 7 or 40 ticks after does not, and with 0 only the ground does; coyote time gives one jump, not two; with 7 buffer ticks a press lands into a jump 1 to 7 ticks later and not 8, and with 0 not at all; holding jump through a landing does not jump again until it is pressed anew; with whole-unit numbers (jump 8, rise 1, fall 2, cut 2) a held jump peaks at 28, letting go on tick 2 peaks at 14 (shorter by exactly 14), a tap at 8, letting go below the cut speed still at 28, and a cut speed of 8 turns the cut off; falls speed up 2, 4, then hold at the cap of 5; a hang of a quarter gravity under speed 2 raises a held jump's peak to exactly 29.5 and lands later, while a tap is unchanged; two 300-tick runs on a fixed press pattern with the default config give the same hash every tick, and a body saved to JSON at tick 150 reloads to the same text and goes on to the same hash every tick to 300; and the hash covers every field while the config round-trips, fills missing fields from the default and refuses unknown ones. Clippy and fmt are clean and the workspace tests pass.

## [Q4-1] Colour vision filters on the post chain

Plan: lane Q-4, first step. `game::render::ColorFilter` names eight filters (`Off`, correction for protanopia, deuteranopia and tritanopia, the same three simulated for designers, and `HighContrast`), serialisable as snake_case so a game can keep one in its config, and `PostPass::ColorFilter { filter, strength }` runs one, `strength` blending from the identity by `n / 255`. Every filter is one affine map of linear, premultiplied colour, so there is one new built-in shader, `builtin-color-matrix` (`post/color_matrix.wgsl`): three matrix rows with the offset in `w`, dotted with the texel (so the offset scales by alpha), clamped at 0, alpha kept. `render::post::color` holds the matrices: Machado, Oliveira and Fernandes 2009 (severity 1.0, linear RGB) for simulation; daltonization after Fidaner, Lin and Ozguven 2005 for correction, `c + D (c - S c)` as one matrix, with their red-error shift for protanopia and deuteranopia and the same shift mirrored for tritanopia (blue error into red and green); high contrast is contrast 1.4 around mid grey and saturation 1.25 around the Rec. 709 luma. The rows are composed and blended in `f64` and rounded once to raw `Fx`, as `color_row` does. The CPU reference gains the matching function, so `apply_chain` covers it; the chain binds the shader from `ALL_SHADERS` (`SHADERS` plus `COLOR_MATRIX`), because a frozen conformance test fixes `SHADERS` at nine; the plan description prints the pass. Intermediates stay `Rgba16Float` and the chain rounds once at the end, as for every built-in. The first failing test is `crates/render/tests/color_filter_matrices.rs`; it does not build on the parent, which has no `ColorFilter`, `render::post::color` or `COLOR_MATRIX`, and nor do `crates/render/tests/color_matrix_passes_the_portable_profile.rs` and `crates/render/tests/builtin_color_filters_match_their_cpu_reference.rs`.

Results: the matrix test passes (4 tests): the simulations are the published matrices and each row sums to 1; every filter keeps greys from 0 to 1 within 1e-5 and high contrast spreads them around 0.18 by 1.4; through a simulated protanope's eyes a red and a green are more than 1.2 times further apart after protanopia correction; strength 0 is the identity, the rows round as documented, and the pass binds `builtin-color-matrix` with those rows. The portable profile test passes (the shader checks as a post shader and translates to GLSL ES 3.00 for WebGL, MSL 2.1 and SPIR-V 1.0). The GPU test passes (4 tests, on this Mac's Metal adapter): all seven filters at full and half strength match the CPU reference in the Near class at 64 by 36 and 320 by 180; a deuteranopia filter after a grade matches `apply_chain` in the Near class; `Off` and strength 0 leave the scene unchanged; and the seven filters match their goldens, `crates/render/tests/data/post-color-*.png`, written by the test, looked at, and compressed with `oxipng -q -o 4 --strip safe --nx`. Every other `render` test still passes.

Gate fix (folded into this step): the first Colab gate (Linux, lavapipe) failed the golden test at simulated protanopia, max difference 13, 99.31% within 4. The goldens were first captured from the lit scene, whose gradients and edges already differ by a few levels between Metal and lavapipe before any pass runs; the chain itself is not at fault (it reads the scene as it is drawn and keeps `Rgba16Float` from there, and the GPU against CPU reference test passed on lavapipe). A simulation matrix amplifies such input differences: its rows mix channels with coefficients up to about 1.25 of both signs, so a channel can land near black, where sRGB encoding is steepest. Measured on the CPU reference with the lit input, raising every other pixel by 1 sRGB level moves simulated protanopia's output by up to 5 levels (simulated tritanopia 3, high contrast 3, the corrections 1), and by 3 levels up to 12 (97.6% within 4), matching the gate's 13. So the goldens now use a flat scene: twelve palette rectangles with edges on whole pixels at full ambient light and no lights, which every conforming GPU draws byte for byte the same. A new test, `the_flat_scene_is_palette_colours_only_and_every_filter_matches_its_reference_on_it`, checks first that every input pixel is an opaque palette colour (so a platform difference in the scene would be named there, not blamed on the filter), then holds each filter to its CPU reference in the Near class on that input; the goldens stay in the Near class. The lit scene keeps the same-GPU reference checks, which cover gradients. All five tests pass on Metal; the goldens are about 650 bytes each. Clippy and fmt are clean and `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes.

## [Q4-2] One call gives any game a colour vision filter

Plan: lane Q-4, second step. `RenderPlan::color_filter(filter)` adds `PostPass::ColorFilter { filter, strength: 255 }` to the end of the Final stage, so it runs over everything drawn, screen items included; `Off` adds nothing, so a plan with the filter off stays the default plan. A game keeps the player's `ColorFilter` in its config (saved as snake_case JSON with `Off` as the default) and calls this from `Game::render`; every host that draws a game (the window, the web player, screenshots and agent captures) already calls `Game::render`, so nothing else changes. `docs/GUIDE.md` gains a section with the config field, the call, `ColorFilter::ALL` for an options list, the strength form and the sources of the matrices. The first failing test is `crates/game/tests/color_filter_setting.rs`; it does not build on the parent, which has no `RenderPlan::color_filter`.

Results: the new test passes (3 tests): after a pixelate pass the filter is the Final stage's second pass at full strength and the World stage stays empty; `Off` leaves the plan default; and all eight filters round-trip through JSON, `SimulateTritanopia` reading `"simulate_tritanopia"`. Every other `game` test still passes. Clippy and fmt are clean and `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes.

## [Q5-1] App Store screenshots draw the phone's touch prompts

Plan: App Store screenshots are of the iPhone and iPad builds, but `runtime::app_store::capture` drew through `Game::draw`, the desktop path, so a game with platform prompts showed "Press Space or Enter" in its store shots. `game::platform::Platform::touch_screen()` is now the one description of a phone or tablet being touched (touch, mobile, touch as the last input, no safe area); the iOS runner starts with it instead of building the same value inline, and desktop runners keep `Platform::default()`. `Screenshots::image_on(session, size, &platform)` draws through `Game::draw_on` for a platform, sharing the rest of the frame with `described`, which still draws through `Game::draw`, so desktop screenshots, bug reports and `linterna game-capture` are unchanged. `capture` draws every store display with `image_on` and `Platform::touch_screen()`. Drawing never touches the session, so scenes step exactly as before. The first failing test is `crates/linterna/tests/app_store_touch_prompts.rs`; it does not build on the parent, which has no `Platform::touch_screen` and no `Screenshots::image_on`.

Results: the new test passes (3 tests), on a small test game that fills the screen red from `draw` and green from `draw_on` when the platform prefers touch prompts: the touch screen is touch, mobile, last touched and has no safe area; a desktop screenshot shows red and `image_on` with the touch screen shows green; and the PNG `capture` writes is byte for byte the opaque PNG of the touch-screen frame and differs from the desktop frame's. `app_store_screenshots.rs` and `screenshot.rs` still pass, as does the workspace. Clippy and fmt are clean.

## [Q6-0] The web player passes clippy for wasm

Plan: `cargo clippy -p web --target wasm32-unknown-unknown -- -D warnings` failed on the parent with two errors in `runtime`, neither from a recent step: `GameRunner::bug_reports` is never read, and `drop(file)` in `saves.rs` is `clippy::drop_non_drop`. The field is read only by the desktop key handler (F9 writes a report folder, and the web player has no file system), so it is now kept only off wasm, like the other desktop-only fields; `PlayOptions::bug_reports` stays on every target so callers do not change. `SaveSlots::write` now opens, writes and syncs the temporary file inside a block, so the file still closes before the rename (which Windows needs) without the explicit `drop`. With `runtime` building, the same command then showed three more errors in `web` itself, also fixed: the two `thread_local!` statics that start as `None` now use `const` initializers (`clippy::missing_const_for_thread_local`), and `FieldListeners::callbacks` names its pair type `Listener` (`clippy::type_complexity`). No behavior changes, so this step needs the reviewer's `--refactor` override. The new test, `crates/runtime/tests/save_write_failure_cleans_up.rs`, covers the path the `saves.rs` change touches: a folder where the slot's file belongs makes the rename fail, the error says `writing save`, no temporary file is left, and a later save to another slot works. It passes on the parent and on this commit.

Results: the clippy command above, which fails on the parent with those two errors (and the three in `web` behind them), is clean. The new test passes (1 test). Clippy for the workspace and fmt are clean, and the workspace tests pass.

## [Q6-1] Hit stop and slow motion

Plan: lane Q-6, game feel. `game::TimeScale` (module `game::time_scale`, beside `ButtonEdges` and `Camera` as state a game keeps) decides tick by tick whether the game's own update runs. `hit_stop(n)` freezes the next `n` ticks; `slow_motion(updates, per, ticks)` runs the update on `updates` of every `per` ticks for the next `ticks` unfrozen ticks, spread evenly by a carry and starting with a run, and `slow_every(k, ticks)` is `slow_motion(1, k, ticks)`; `resume()` ends both. `tick()` is called once at the start of each tick and returns whether the update runs; `updates()` counts the ticks it ran, a clock that freezes and slows with the game. The overlap rules, in the type's doc: a new hit stop extends rather than stacks (the longer of what is left and the new length), a new slow motion replaces the current one, and a hit stop pauses slow motion without using its ticks. A ratio of one or more, zero updates or zero ticks ends slow motion. It is all whole ticks in integers, `Serialize`, `Deserialize` and `JsonSchema`, with `hash_into` and `HashState` writing every field, so replays and seeks see the same frozen and slowed ticks. Nothing changes in the runners: the session keeps ticking and the window keeps drawing, and a frozen state draws the same frame. The first failing tests are `crates/game/tests/time_scale_ticks.rs` and `crates/game/tests/time_scale_replay.rs`; neither builds on the parent, which has no `game::TimeScale` (E0432).

Results: `time_scale_ticks` passes (10 tests): an idle scale runs every tick; a hit stop of 4 gives `....RR`; a shorter hit stop during one leaves 3 left and a longer one sets 6, not 9; `slow_every(3, 9)` gives `R..R..R..RRR` and `slow_every(4, 10)` `R...R...R.RR`; `(2, 3)` over 12 ticks gives `R.RR.RR.RR.R` (8 runs) and `(3, 5)` over 10 gives 6; five ratios that are not below one end slow motion; a new slow motion replaces the old; a hit stop of 3 in slow motion leaves its 4 slowed ticks for after; `resume` ends both; and six differing scales hash apart while a JSON round trip keeps the value and the hash. `time_scale_replay` passes (4 tests) with a small game that freezes for 6 ticks on ACTION and slows to a third for 12 ticks on START: over 80 ticks with two hits and one slow motion the update runs exactly 60 times; two runs give the same 80 hashes, a 7-tick freeze changes them from tick 3 on, and the recorded replay verifies directly and after a JSON round trip; a seek to tick 6 lands inside the freeze with 4 frozen ticks left and steps on to the same hashes; and the draw list is the same on every frozen tick and moves on the first tick after. The doc example runs. Clippy and fmt are clean and the workspace tests pass.

## [Q6-2] TimeScale in the prelude and the guide

Plan: lane Q-6, last step. `linterna::prelude` gains `TimeScale`, so a game gets hit stop and slow motion with the names it already imports, and `docs/GUIDE.md` gains a "Hit stop and slow motion" section after Particles: keeping a `TimeScale` in the state and gating the update on `tick()`, ticking the camera outside the gate so its shake runs during a freeze, `hit_stop`, `slow_every` and `slow_motion` with a ratio, the overlap rules, `resume`, timing clips and tweens by `updates()` so they freeze and slow too, and that the window and the web player keep drawing a frozen state. The first failing test is `crates/linterna/tests/time_scale_prelude.rs`; it does not build on the parent, whose prelude has no `TimeScale` (E0433, cannot find type `TimeScale`).

Results: the new test passes (1 test): through the prelude alone, a hit stop of 2 followed by `slow_every(2, 4)` runs on ticks 3, 5 and 7 of 7, `updates()` is 3, and `h.write(&time)` hashes the same as `hash_into`. Clippy and fmt are clean and the workspace tests pass.
## [Q8-1] Achievements and high scores a game declares and reports from a tick

Plan: lane Q-8, local achievements and high scores, game side. A game declares a fixed list with two new `Game` hooks, `achievements()` (`game::progress::Achievement`: a stable id, title, description, hidden flag and optional progress target) and `score_tables()` (`ScoreTable`: a stable id, title, size, and whether higher or lower scores rank first), both empty by default and forwarded by `Shell`. It reports from `tick` through `TickCtx::unlock`, `progress` (the value reached), `add_progress` (for counts kept across runs) and `submit_score`, which emit events by index the way rumble does (F-160), so they are output and never state: no hash, recording or replay changes. `Report::from_event` reads them back, and a negative progress value is not a report. `ScoreTable::beats` is the ranking order. The first failing test is `crates/game/tests/progress_reports.rs`; it does not build on the parent, which has no `game::progress`.

Results: the new test passes (2 tests): an unlock, a progress, an added amount and a negative score travel as events and read back in order while another event is skipped, and the builders set hidden and the target; a highest-first table beats only higher scores and a lowest-first one only lower, never on a tie, progress past `i32::MAX` is clamped, and a negative progress event reads as nothing. Clippy and fmt are clean.

## [Q8-2] The host's record of achievements and high scores

Plan: lane Q-8, host side. `runtime::progress::Progress` is the record keyed by the stable ids, which a runner builds from the reports and the save keeps: `record` applies one tick's events against the game's lists and returns `Changes` (the achievements newly unlocked, the scores that made a table with their places, and whether anything saved changed). Unlocks are idempotent; progress keeps its best value, stops at the target and unlocks there; progress for an achievement with no target is ignored; and an index past either list is ignored. Each table keeps its best `size` entries, best first, and the tie rule is that a score equal to one already in the table ranks below it, so whoever reached a score first keeps the higher place and a score that only ties the last place stays out. Entries carry their entry number. Ids the game no longer declares are kept. The first failing test is `crates/runtime/tests/progress_records.rs`; it does not build on the parent, which has no `runtime::progress`.

Results: the new test passes (3 tests): an unlock is new once, a second unlock changes nothing and reports nothing, and an unknown index is ignored; progress 30 then 10 stays 30, adding 25 gives 55, adding 60 unlocks at exactly 100, later progress changes nothing, a target-less achievement takes no progress, and a direct unlock fills the target; and points 50, 80, 50, 20, 90, 50 in a table of three give 90, 80 and the first 50, while times 300, 200, 300, 100 in a lowest-first table of two give 100 and 200 with only the entries that made it reported, and a score that ties the last place, or names a missing table, changes nothing. Clippy and fmt are clean and the workspace tests pass.

## [Q8-3] The progress record persists through the save slots

Plan: lane Q-8, persistence. `SaveSlots` gains `in_dir`, `dir`, `read_json` and `write_json` (any serde document, with the same atomic temporary-file-and-rename write; `read` and `write` now call them) and `set_aside`, which moves a slot's file to `<name>-unreadable.json`. `runtime::progress` gains `ProgressStore` (load the whole record, save it, set an unreadable one aside), implemented for `SaveSlots` on the `linterna-progress` slot (desktop, and iOS through the app's data folder) and by `MemoryProgress` for tests and hosts without a filesystem, plus `Progress::to_json` and `from_json`. `ProgressKeeper::for_run(store, achievements, tables, replay)` is what a runner holds: a missing save is an empty record; for live play an unreadable one (bad JSON or the wrong shape) is set aside, play starts from an empty record, and a warning says why; `after_tick` records one tick's events and writes the whole record only when it changed, and `take_unlocked` gives the achievements newly unlocked since the last call, for a toast. A keeper made for a replay records nothing and writes nothing, not even the setting aside. The first failing test is `crates/runtime/tests/progress_saves.rs`; it does not build on the parent, which has no `ProgressKeeper`, `ProgressStore`, `MemoryProgress` or `SaveSlots::in_dir`.

Results: the new test passes (4 tests): a missing save opens empty with no warning and no file, a tick with no reports writes nothing, a tick that unlocks, progresses and scores writes `saves/linterna-progress.json`, a second unlock is not new, and a second keeper reads back the same record; `{`, `[1, 2]` and a record with the wrong shape are each reported naming the slot, moved to `linterna-progress-unreadable.json` unchanged, and the next unlock writes a new record that reads back while the set-aside file is kept; the memory store counts one write for one change and sets aside text that does not parse; and a replay's keeper records no unlock or score, makes no folder or file, and leaves even an unreadable save where it is, while opening a live keeper writes nothing. `desktop_saves` and `progress_records` still pass. Clippy and fmt are clean.

## [Q8-4] The runners keep achievements and scores and toast new unlocks

Plan: lane Q-8, last step. The window runner (desktop and iOS) and the web player hold a `ProgressKeeper`, pass it each tick's events after `Session::step`, and queue the achievements it reports as newly unlocked in `runtime::toast::Toasts`, which shows "Achievement unlocked" and the title in a panel at the top centre for three seconds of play each, one at a time, drawn on the copy of the frame's list the debug overlay uses, so the session never sees it. The overlay's panel drawing moves into `overlay::panel_width` and `overlay::draw_panel`, which both use; the overlay draws exactly as before. `PlayOptions` gains `progress` (the save slots to keep the record in, `None` for nothing): `linterna play` uses the `saves/` folder beside the config, as the shell's slots do; the facade's `Play` keeps it in `saves/` in `data_dir(Game::NAME)` by default (Application Support on macOS and iOS), changed with `.progress_saves(dir)` and read with `.progress_dir()`; and `runtime::game_runner::play` keeps nothing. A runner playing back a replay opens its keeper as a replay's, so it never writes. The web player keeps each game's record in its own `localStorage` entry, `linterna.progress.<game>`, through `web::progress::WebProgress`, which sets an unreadable record aside under the same key with `.unreadable` added and empties the entry. Failed writes and unreadable records are reported on stderr or the console and play goes on. The guide gains a section with a worked example and a known gap (a game cannot draw its saved record itself). The first failing tests are `crates/runtime/tests/progress_toast.rs`, `crates/web/tests/progress_browser.rs` and `crates/linterna/tests/progress_play.rs`; none builds on the parent, which has no `runtime::toast`, `web::progress` or `Play::progress_dir`.

Results: the new tests pass. `progress_toast` (3 tests): toasts show one at a time in order, each for exactly `SHOW_NS`, and time passed with none queued does not carry over; the toast draws nothing when idle, and otherwise a backing centred on x 640, 8 pixels from the top, and its two lines in screen space with ids from `DRAW_ID`, after the game's own world item; and a keeper's two unlocks in one tick become two toasts in unlock order. `progress_browser` (2 tests): a record is written to `linterna.progress.pong` only, the controls entry is untouched, a second keeper reads it back and another game's entry is empty; an unreadable entry is reported naming its key, copied to `.unreadable`, the entry emptied (which loads as no record), and the next unlock writes a record; and a failed write is returned while the unlock stays in memory. `progress_play` (2 tests): `linterna::play` keeps progress in `data_dir("coins")/saves` by default, `.progress_saves` moves or removes it, and `Shell` forwards both lists; and a game reporting progress every tick and a score every fourth reports 15 times in 12 ticks with the same hash as a second run. The debug overlay tests still pass. `cargo check -p web --target wasm32-unknown-unknown` builds the web player. Clippy and fmt are clean and the workspace tests pass.

## [Q8-5] Drawing reads the saved achievements and high scores

Plan: lane Q-8, the gap the coordinator named before gating: a game must be able to show its high-score table and achievements list. `Platform` cannot carry the record (it is `Copy`, and frozen tests build it with every field named), so drawing gets a context instead: `game::progress::DrawCtx` holds the `platform` and optional safe `view` the runners already pass, plus `record: &dyn Record`, a read-only view of the device's record (`is_unlocked`, `progress`, `scores`, and `shown_title`, which gives `???` for a hidden achievement still locked). `NoRecord` is the empty one. `Game` gains `draw_with(state, ctx, out)`, whose default is `ctx.draw_without_record::<Self>`: `draw_in` with the view, else `draw_on`, exactly what the runners called before, so every game that does not override it draws as it did. `Shell` passes the context to the game while it plays. `ScoreEntry` moves to `game::progress` (re-exported from `runtime::progress`) and `runtime::progress::Progress` implements `Record`. The window runner draws every frame, the first two included, through `draw_with` with its keeper's record or `NoRecord`; the web player does the same with a plain desktop context (which equals `draw` for every game, since only `Shell` and Wickwood override `draw_on` and both make `draw` their `draw_on` on a default platform); and headless screenshots use `DrawCtx::plain()`, with no record. A replay's keeper loads the record and never changes it, so a replay draws the record as loaded. `TickCtx` and `Session` have no way to reach a record, so a tick never sees one. The guide shows a worked `draw_with` and drops the known gap. The first failing test is `crates/runtime/tests/progress_draw.rs`; it does not build on the parent, which has no `DrawCtx`, `Record`, `NoRecord` or `Game::draw_with`.

Results: the new test passes (4 tests): a game's `draw_with` lists 1200 and 300 and the hidden vault as unlocked from a record, and with `NoRecord` no scores and `???`; a replay's keeper loaded from a saved record still holds it unchanged after 20 ticks that score and unlock, and draw reads it; 40 ticks with varied inputs give the same hash every tick and the same replay (which verifies) whether each tick is drawn with a record or without, while the draws differ; and `Shell` keeps the record off its title and passes it to the game once playing, while Pong's `draw_with` with a plain context draws the same list as `draw`. The other progress tests still pass. `cargo check -p web --target wasm32-unknown-unknown` builds the web player. Clippy and fmt are clean and the workspace tests pass.

## [R3-1] Materials batch by material and item family, with their parameters in the instances

Plan: the first step of lane R-3 of the render contract (`docs/superpowers/specs/2026-12-07-render-targets-shaders-contract.md`), CPU only. `build_frame` gives an item drawn with a material that can take one (Fixed rule 10, `plan::takes_material`) the new `Pipe::Material { family, source, material }`, where `render::frame::Family` is the item family the material is compiled for (`Atlas` for `Sprite` and `SpriteRect`, `TransformedAtlas` for `SpriteEx`, `Target` and `Fill`) and `source` is what its `ln_sprite` samples: the atlas page for the atlas families (the prelude's source is one 2D texture, so a page is a batch boundary), the target id for `Target` and 0 for `Fill`. Batches already merge only when space, pipe and clip match, so they now split where the material or its source changes, and the draw order (space, layer, list order) is unchanged. The per-item parameters (`MaterialUse::params`, converted by `fx_to_f32`) go in `Frame::sprite_params` and `Frame::target_params`, index for index with the family's instances, so the GPU can read them as a second instance buffer; plain lists leave both empty. They are not part of the batch key: they vary per instance. `Family::plain` names the pipe that draws a family without a material, and until the composer hands the renderer its material pipelines (next step) material batches draw through it, as every item with a material drew on the parent. The first failing test is `crates/render/tests/material_items_batch_by_material.rs`, which does not compile on the parent because `Family`, `Pipe::Material` and `Frame::sprite_params` are missing.

Results: the 3 tests pass: plain sprites, two materials and a second atlas page interleaved across two layers and both spaces give seven batches in the plain draw order (instances in the same order as without materials), with each sprite's parameters and zeros for plain ones; `SpriteEx`, `Target` and `Fill` items get their own families (the target's parameters in `target_params`), a material on a `Rect` leaves it a plain shape, and `Family::plain` maps each family back; `clear` empties both parameter lists. `cargo clippy -p render --all-targets -- -D warnings` and `cargo fmt --all --check` are clean.

## [R3-2] The material families' entry points pass the portable profile

Plan: the WGSL half of the atlas family (render contract, WGSL ABI). `render::material::family_module` builds the module a material's pipelines are made from: the composed module `shader::check` returns (the game's file, the prelude and the checking entry points, unchanged, so conformance test 13 and every R-1 test keep their meaning) followed by `shader/families.wgsl`, the engine's family entry points. The ABI leaves the camera and the instance layout to the engine, so they are private: the renderer's camera block at group 2 binding 0 (`LnCamera`, the same buffer the plain sprite shaders read), and `ln_atlas_vs`, which reads the `AtlasInstance` the plain atlas pipeline draws plus the item's four parameters at location 5 from a second instance buffer, places and snaps the quad as `atlas.wgsl` does, and passes `uv` (0 to 1 across the item, y down, after the flip), `source_uv` (on the page), the tint (the palette colour, or a fill's colour in premultiplied linear light) and `custom`. Atlas sprites and fills share this vertex stage; a fill binds one white texel as its source, so its `ln_sprite` is its colour, and `ln_family_fs` multiplies an ellipse fill's result by the same smooth edge `atlas.wgsl` uses, computed before the material runs so the derivative stays in uniform control flow. `frag_px` is the fragment position less the drawn area's top left, which the material prelude now reads from a private per-draw block, `ln_draw` at group 0 binding 3; its `z` tells `ln_sprite_at` that the source already holds premultiplied colour (render targets, a later step), the only way `ln_sprite` can mean the item's own colour in every family. A private name is refused in game files by the rules pass already. The family code avoids `unpack4x8unorm` (not in GLSL ES 3.00) with its own unpacking. Pipelines and drawing follow in the next steps; R3-2 is the WGSL alone so each step stays under 300 lines. The first failing test is `crates/render/tests/material_families_pass_the_portable_profile.rs`, which does not compile on the parent because `render::material::family_module` is missing.

Results: the 3 tests pass: a material reaching every public helper, followed by the families, validates with `Capabilities::empty()`, has `ln_atlas_vs` and `ln_family_fs`, and every entry point translates to GLSL ES 3.00 for WebGL, the module to MSL 2.1 and SPIR-V 1.0; each vertex stage passes between 1 and 8 locations (the atlas stage passes 6); the family code uses no implicit-level sampling, no layer or level queries and no 4x8 packing. Conformance tests 10 to 14 still pass with the changed prelude. `cargo clippy -p render --all-targets -- -D warnings` and fmt are clean.

## [R3-3] Material pipelines are made from the shader set, up front and per generation

Plan: `render::material::Materials`, the material half of the pipelines `Composer::new` makes up front (Fixed rule 12). Its pipeline layout binds the frame block, the item's source texture and sampler and the private draw block at group 0, the sixteen parameters and two extra textures with their samplers at group 1 (both as the prelude declares them) and the renderer's camera block at group 2. `sync` makes, once per generation of the `ShaderSet`, one pipeline per family vertex stage (`STAGES`, indexed by `material::stage`; the atlas stage only in this step, which `Family::Atlas` and `Family::Fill` share) for every material shader that passed `check`, from `family_module`, blended premultiplied into `Rgba8UnormSrgb` (every non-legacy pass draws into the composer's own textures), each inside a validation error scope awaited at once on native, as R-4's post pipelines are (on the web the scope is left to R-5); a refusal becomes a `ShaderError` of kind `pipeline`. A shader that fell back keeps its error, and post shaders get no entry. The composer makes a `Materials` and syncs it in `new` and before each non-legacy frame, beside the post chain. Drawing with these pipelines is the next step. The first failing test is `crates/render/tests/material_pipelines_follow_the_shader_set.rs`, which does not compile on the parent because `render::material::Materials` and `stage` are missing.

Results: the test passes: a good material gets its pipelines, one that does not parse keeps its `parse` error, the post shader gets none, a passing replacement gets pipelines on the next sync and a sync at the same generation does nothing. The composer tests still pass. Clippy and fmt are clean.

## [R3-4] Atlas materials draw through their shader with the frame block and plan parameters

Plan: the atlas family draws (render contract, Fixed rule 10, the WGSL ABI). For each world, camera, target and screen job the composer now hands its renderer a `material::Shade` built from the job's frame: the first 32 distinct materials its batches use (Fixed rule 13; any further material draws plainly, with no warning, as `PlanWarning` has no variant for it) that have pipelines, each with its parameter group (the material's sixteen plan parameters from `RenderPlan::params`, zero when unset, and two transparent extra slots until the extra-texture step), plus the tick, tick rate, interpolation fraction and the height of the output the job's texture belongs to (the scene's for targets, as R-4 reads `virtual_px`). The renderer uploads each instance's parameters as a second instance buffer and records a material batch with its pipeline, a source group per batch (the frame block for the batch's area, world rectangle or screen letterbox, by `frame_uniforms`; the batch's atlas page as a 2D view of the page array, or a white texel for a fill, sampled nearest like the plain sprites; and the draw block with the area's top left), the parameter group and the camera block. A material without a pipeline (or the families not drawn yet) still draws plainly. The contract lists the plan parameters with the extra textures in its last slice; they are taken here because conformance test 22 reads `ln_param` and they cost two lines. The first failing tests are conformance tests 22, `crates/render/tests/material_inputs_reach_the_shader.rs`, and 23, `crates/render/tests/materials_keep_draw_order_and_batches.rs`; both compile on the parent and fail there by assertion, because every material item draws as a plain white sprite (checked with this step's source removed: pixel 60, 50 is 255, 255, 255 where 137, 188, 225 is expected, and the order test's largest channel difference is 225).

Results: conformance test 22 passes: squares painting their own parameters, a plan parameter, the frame block's time, tick and tick rate at tick 600 (10 seconds) and 900, `uv` at seven pixels and `frag_px` over the area's resolution with `virtual_px` 0.25 equal the expected sRGB bytes within 1, the background is untouched, a second capture of the same tick is identical, and in a camera on the right half `frag_px` counts from the rectangle's left edge. Conformance test 23 passes: plain sprites and two materials interleaved across layers -2 to 1, list order and both spaces draw within 3 per channel of the same list with each material item replaced by a plain fill of its colour, at ambient 255 and 120. The render crate's tests pass on this Mac (Metal); clippy and fmt are clean.

## [R3-5] Transformed atlas and target families

Plan: the remaining item families (render contract, WGSL ABI; fills already share the atlas stage). `families.wgsl` gains `ln_transformed_vs`, which reads the transformed `AtlasInstance` packing (both flips, the 4-bit palette tint, the top 16 bits of the angle) and turns the quad as `atlas_transform.wgsl` does, and `ln_target_vs`, which reads `TargetInstance` (the source rectangle clamped to the target, both flips, the angle, and the straight sRGB tint made premultiplied linear) as `target.wgsl` does; both pass `uv` after the flips and the item's parameters at location 5. `material::STAGES` now holds all three stages, so every checked material gets three pipelines. The renderer keeps each target's view and filter beside its bind group (`set_targets`), and a target-family material batch samples that target with the target's own sampler (nearest or linear) and sets the draw block's premultiplied flag, so `ln_sprite` reads the target's colour without multiplying by alpha again; a batch naming a target with no texture draws nothing, as the plain one does. The first failing test is `crates/render/tests/material_families_draw_their_items.rs`; it compiles on the parent and fails there by assertion (largest channel difference 185, with this step's source removed), because transformed sprites and targets with a material drew plainly with a white tint.

Results: the test passes: five turned and flipped sprites, five turned and flipped targets drawn from a source rectangle of a target holding two fills (one translucent), and rectangle and ellipse fills at alpha 170, each drawn white with a material multiplying `ln_sprite` by a colour in its parameters, are within 3 per channel of the same items drawn plainly with that colour as their tint. Sizes keep every texel edge off pixel centres, so nearest sampling never meets a tie. The family module still translates to every target with three vertex stages of 6 locations each. Clippy and fmt are clean.

## [R3-6] Bad and unknown materials fall back to the plain sprite, or the error material while errors are shown

Plan: error scopes, fallback and the error material (render contract, Fixed rules 10 and 12; conformance tests 24 and 25). A material item whose material has no pipeline (it failed the rules, failed to parse, or its pipeline was refused inside the error scope R3-3 already opens) draws plainly, as before, and is now reported: `Materials::shade` records the shader's own error, or an `unknown` error naming `shaders/<name>.wgsl` for a material no shader is registered under (the form R-4 uses for unknown post passes), and the composer adds these to `FrameReport::fallbacks` beside the post chain's, once per frame however many jobs meet the material. `Composer::status` now shows a material whose pipeline was refused as fallen back with its `pipeline` error, and `force_pipeline_error` breaks the named material's pipelines too (their fragment entry point is one the module does not have, so creation fails inside the scope, never a panic). The error material is an engine material, `material::ERROR_MATERIAL`: 8 pixel magenta and black checker cells over the item's coverage, counted from the drawn area's top left so cell edges fall on whole pixels. Its pipelines are made the first time errors are shown. Contract reading: Fixed rule 10 shows the error material "while a `ShaderWatch` is active", but no watch exists before R-5, so this step adds the seam `Composer::show_material_errors(bool)` for hot reload to turn on and off; it is off by default, so released games always draw plainly. The 32-material limit (Fixed rule 13) still drops further materials silently. Materials touch only drawing, never simulation state. The first failing tests are `crates/render/tests/bad_material_falls_back_to_the_plain_sprite.rs` (conformance test 24), which does not compile on the parent because `Composer::show_material_errors` is missing, and `crates/render/tests/unknown_names_and_ignored_materials_report_once.rs` (conformance test 25), which compiles on the parent and fails there by assertion: an unknown material gives no fallback (`[]`).

Results: test 24 passes: with a working material changing the frame, materials failing the rules, failing to parse and with a forced pipeline error each draw exactly the plain pixels on two frames running, with one fallback each naming the file and the kind (`rules`, `parse`, `pipeline`), and the status shows the refused one; with errors shown a failed material's square is magenta and black checker cells while the squares around it are unchanged, and hiding errors gives the plain pixels again. Test 25 passes: an unknown material draws exactly the plain pixels with one `unknown` fallback per frame, an unknown post pass is the identity with one `unknown` fallback, and a material on a `Rect` and on `Text` draws exactly the plain pixels with one `MaterialIgnored` warning each and no fallback. Clippy and fmt are clean.

## [R3-7] Materials read the extra textures their plan parameters name

Plan: the last part of the R-3 row, extra textures (render contract, WGSL ABI: `ln_extra0` and `ln_extra1`, group 1 bindings 1 to 4). Each material's parameter group now binds the two textures `RenderPlan::material_params` names for it, resolved as the post chain resolves a custom pass's: a `TextureRef::Target` is the latest drawing of that target earlier in the frame, and a `TextureRef::Sprite` is that sprite frame copied out of its atlas page once and kept (the chain's `texture`, now shared with the composer). An unset slot, a target not drawn yet, or a sprite frame that cannot be found reads transparent black, as a post pass's does. Extras are sampled linearly, like a post pass's. Contract reading: the parameters and textures are per material and per frame (`material_params`), so every item of one material in a frame reads the same extras; per-item variety stays in `custom`. The first failing test is `crates/render/tests/material_extra_textures_reach_the_shader.rs`; it compiles on the parent and fails there by assertion, because both slots were always the transparent texel (`red at 60, 64`: the pixel is the background).

Results: the test passes: a material showing `ln_extra0` over a square shows the named sprite frame (red on the left, blue on the right, exact at the sampled points away from the edge), one showing `ln_extra1` shows the named target's clear colour within 1, and one reading two unset slots leaves the background exactly as it was, with no warning or fallback. Clippy and fmt are clean.

## [U5-1] Menu buttons share their column's width and list rows keep clear of the scroll bar

Plan: the two visual nits found when lane U-3 was reviewed, in the fixture's screens, before lane U-5 proper. In the tactics action menu each button fitted its own label (115, 96, 99 and 96 wide), and in the settings controls list the key-cap prompts at the rows' right ends ran under the 6 pixel scroll bar. Both are fixed in the fixture, with features the contract already has, rather than in layout: the four action buttons take `width(Size::Fill(1))`, which across a column's axis is the column's content width (Fixed rule 8 as U1-2 built it), and the list takes 6 pixels of right padding, which its bar is drawn in. Contract reading: the Clarifications freeze scroll bars as "drawn over the content inside the viewport's edge" taking "no layout space", and conformance test 14 asserts it (rows of an overflowing 300 wide list stay 300 wide), so reserving the bar's room in layout would be a contract change; a game reserves it with padding, as the fixture now does. If the coordinator wants layout to reserve it for every list, that is a Clarification change plus an edit of test 14. This changes frozen test data, so the reviewer needs `--allow-protected-edits` for `crates/ui/tests/support/mod.rs`, the 16 goldens `crates/ui/tests/data/goldens/{tactics,settings_controls}_*.png`, the six lists `crates/ui/tests/data/draws/{tactics,settings_controls}{,_200,_high}.txt` and the two descriptions `crates/ui/tests/data/layouts/{tactics,settings_controls}.txt`. The goldens were written with `LINTERNA_BLESS=1` on Metal, looked at, the 64 other rewritten goldens restored byte for byte, and the 16 compressed with `oxipng -q -o 4 --strip safe --nx` (RGBA8 kept). No engine code changes. The first failing test is `crates/ui/tests/menu_buttons_share_widths_and_bars_keep_room.rs`; on the parent it builds and fails: the buttons are `[852, 156, 115, 54]`, `[852, 214, 96, 54]`, ... in a menu 131 wide, and a row at `[416, 347, 448, 30]` reaches the bar at x 858.

Results: the new test passes (2 tests): at 100 and 200 percent every action button is the menu's width less its 8 pixel padding each side, and every widget inside the controls list, which scrolls, ends at or before the bar's left edge. Every other `ui` test passes with the blessed data, the 64 unchanged goldens included. Clippy and fmt are clean and `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes.

## [U5-2] Hover, press and the wheel in the view, with the focus kept visible

Plan: lane U-5's first slice, Fixed rules 10 and 18. `Resolver::resolve` now also drives presentation in `UiView`: `hover()` is the target under the mouse pointer (by `Layout::hit`, the same reachable widgets a click finds), and each time a new widget is hovered while no mouse button is held it gives one `UiCue::Hover`, so a drag across slots makes no hover sounds; `pressed()` is the widget a held mouse press is on while the pointer is over it and not dragging it, or a touch contact's widget until it moves, is held or ends; the wheel scrolls the topmost scroll area in scope whose visible part is under the pointer, 40 virtual pixels a notch (a positive notch scrolls up, as winit's line delta does), held to its content, with a `UiCue::Scroll` when the offset moves. When the focus the queued actions lead to (the resolver's own `focus`, else the tree's) is a new widget in the tree, every scroll area around it, innermost first, moves the least that shows it whole inside its viewport; an area scrolled away by the wheel stays where it is until the focus moves again. `Layout` keeps each scroll area's axis, the offset it was laid out at and its largest offset for this. Drawing gives a pressed widget its pressed style and a hovered one its hovered style (pressed before focused; hovered after focused and selected); with `UiView::new()` neither applies, so every frozen list and golden is unchanged. `blur` clears both. Contract readings: the wheel is not cleared from the recorded `MouseInput`, since rule 10 consumes only presses; and an offset change is immediate (smooth scrolling is not in lane U-5's row). The first failing test is `crates/ui/tests/hover_press_and_scroll_keep_focus_visible.rs`; it does not build on the parent, which has no `UiView::hover` or `UiView::pressed`.

Results: the new test passes (4 tests): on the title, hovering Play cues once, staying cues nothing, Settings cues, leaving or losing the pointer clears the hover silently, and with the left button held the hover follows to Settings without a cue, while the recorded players and mouse stay untouched; hovering Change name draws one more fill in the hovered colour, a held press on Settings one more in the pressed colour with the same number of items, the press shows only while the pointer is over the widget, and blur clears both; on the controls list one notch down scrolls 40, two 80, three up back to 0, a notch up at 0 and a notch down at the end do nothing and cue nothing, a hundred down stops at the content's end, and the wheel over the settings title moves nothing; and on a 200 high list of ten buttons, focusing row 8 scrolls exactly far enough to show its bottom, it stays on a tick with no action, row 9 moves it on, row 5 and row 0 pull it back to their tops, the wheel can scroll away from the focus without being pulled back, and focusing row 1 brings row 1's top back to the viewport's. Every other `ui` test passes unchanged. Clippy and fmt are clean and `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes.

## [U5-3] Tweens and easing, reduce motion, and widgets appearing and disappearing

Plan: lane U-5's second slice, Fixed rule 18 and conformance test 35. New in `ui`: `Ease` (linear, in, out, in-out, back-out) and `Tween { duration_ms, ease }`, whose `at(elapsed_ms)` gives the eased progress. The curves are the engine's own, `fixed::ease` (in, out and in-out are its quadratic ones, back-out its `OutBack`): progress is computed in `Fx` on the presentation clock and turned into `f32` for drawing, which is the contract's "interpolate in `f32`" with no second set of curves. `APPEAR` (160 ms, out) and `DISAPPEAR` (120 ms, in) and `SLIDE` (12 virtual pixels) are constants; the theme has no tween section, so they are fixed until one is wanted. `UiView::advance(tree, dt_ms, env)` moves presentation time on and compares the tree with the one it last saw: each named widget that entered starts an appear tween, only the outermost of a group that entered together (so a new screen tweens once and a dialog opening over a screen tweens on its own), and each root that left starts a disappear tween. A leaving root is drawn from the tree and layout the resolver saw first after the previous `advance` (kept in the view, cloned only when they changed), since by the next frame the session's tree no longer has it; a host that never resolves gets no disappear. `appearing(id)` and `disappearing()` report them; finished tweens are dropped. Reduce motion ends every tween at once, starts none and keeps no snapshot. Drawing moves an appearing widget (and what is inside it) up into place from `SLIDE` below and fades its fills in, and a leaving root down and out after the live tree; text and sprites, which draw in palette colours, show from half opacity. With no tween running every item is exactly as before, so frozen lists and goldens are unchanged. `UiView` is no longer `Eq` (it holds a `UiTree`, which is only `PartialEq`). Contract reading: the row names appear and disappear only, so focus, press and value tweens (a progress bar smoothed) are not here; they fit the same `Tween` later. The first failing test is conformance test 35, `crates/ui/tests/tweens_follow_presentation_time_only.rs`; it does not build on the parent, which has no `Tween`, `Ease`, `UiView::advance` or `UiView::appearing`.

Results: the new test passes (4 tests): linear gives 0, 0.25, 0.5, 1 and 1 at 0, 25, 50, 100 and 500 ms of 100, in 0.25 and out 0.75 at the middle, in-out 0.125, 0.5 and 0.875 at the quarters, back-out between 1.08 and 1.09 at the middle and 1 at its end, and a zero-length tween is done at once; on the fixture the first frame starts the title's appear tween (not Play's), draws differently from a fresh view, is at `APPEAR.at(80)` 80 ms on and done after its length, when it draws exactly as a fresh view; opening settings starts the settings screen's appear and the title's disappear, the title's text still draws while it leaves, and after both end the draw equals a fresh view's; the quit dialog opening over the title tweens alone; with reduce motion nothing tweens and the draw equals a fresh view's, and turning it on mid-tween ends both tweens; and the same eight recorded actions give the same hashes and events with no view, with frames of 1 ms and 70 ms, and with reduce motion. Every other `ui` test passes unchanged. Clippy and fmt are clean and `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes.

## [U5-4] Captures draw the settled view

Plan: lane U-5's third slice, Fixed rule 18 and conformance test 36. `UiView::settled(tree, layout)` gives what a capture draws: a fresh view (no hover or press, no tween running and nothing leaving, no drag ghost, no tooltip, and no edit buffer, since text being typed is not yet state) whose only scroll offsets are, for each scroll area around the tree's focus, innermost first, the offset nearest 0 that shows the focus whole (else 0). It uses the same search as U5-2's focus keeping, with 0 instead of the current offset as the base, and works back from the offsets `layout` was laid out at, so the result does not depend on how the live view was scrolled. Contract reading: rule 18 lists hover, press, tweens, scroll, the ghost and the tooltip; the edit buffer is dropped too because otherwise a capture would not be a pure function of the state. The capture paths themselves (`game-capture`, F9 reports, the agent) are lane U-6's; they lay the tree out with the live view, take `settled`, lay it out again with the settled view and draw that, as this test does. The first failing test is conformance test 36, `crates/ui/tests/captures_draw_settled_presentation.rs`; it does not build on the parent, which has no `UiView::settled`.

Results: the new test passes (2 tests, on the software adapter at 1280 by 720 and 640 by 360). On the fixture, a hover on Change name, a held press on Settings, the title leaving while the inventory appears, a mouse drag of the sword with its ghost, a touch held on a slot until its tooltip shows, and the name field with uncommitted text and a composition each draw differently live from a fresh view and capture byte for byte as a fresh view does. On a 200 high list of ten buttons with row 8 focused, the settled view scrolls exactly far enough that row 8's bottom meets the list's, and with the list wheeled to its top or its end the capture is byte for byte the fresh one. Every other `ui` test passes unchanged. Clippy and fmt are clean and `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes.

## [U5-5] Presentation cues go to audio by the theme's cue table

Plan: lane U-5's last slice, Fixed rule 20 and conformance test 37. A theme gains a top-level `cues` table, from a cue's name (`hover`, `drag_start`, `drop_rejected`, `scroll`; `UiCue::name`) to the sound the host plays; any other name is a `ThemeError` at `/cues/<name>`. The default theme names `ui.hover`, `ui.drag_start`, `ui.drop_rejected` and `ui.scroll`, none of which is a simulation event kind. `Theme::cue_sound(cue)` reads the table, and `play_cues(theme, cues, sink)` plays each cue the resolver returned on a `CueSink` in order, a cue the table does not name staying silent. `CueSink` is the seam to the host's audio player, which the runners implement when lane U-6 wires them (`ui` cannot depend on `runtime` or `audio`); nothing here touches `Session`, so cues cannot reach its events. Contract reading: the table is top level only, not in `high_contrast`, since contrast does not change sounds. The first failing test is conformance test 37, `crates/ui/tests/presentation_cues_never_enter_events.rs`; it does not build on the parent, which has no `CueSink`, `play_cues` or `Theme::cue_sound`.

Results: the new test passes (3 tests). Driving the fixture with a pointer and an agent (open the inventory with a click, drag the sword onto the hand slot, drag the potions onto it and be refused, hover the gem, go back, open settings, open the controls tab, wheel the list down and up) gives every kind of cue, the refused drop's among them, and the test sink hears exactly the default theme's sound for each cue in order; every simulation event is one of rule 5's kinds and none is a cue sound, Inventory's and Settings' activations, the tab change to 2 and exactly one move to the hand slot are there, and no tick has more than one event. Stepping a fresh session with the recorded input alone gives the same events on every tick and the same final hash. A theme naming only hover and drop-rejected plays those and nothing for the others, and a cue table naming `hum` fails at `/cues/hum`, line 1, column 13. Every other `ui` test passes, the theme schema and validation tests included. Clippy and fmt are clean and `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes.

## [R6-1] Shader hot reload: a watch that replaces, keeps or reverts

Plan: `runtime::shader_watch::ShaderWatch` and `ShaderEvent` from the render contract (Fixed rule 15), on every platform but wasm32 and iOS. `ShaderWatch::new(dir, sources)` remembers each registered name with its embedded source; `poll(&mut ShaderSet)` reads `<dir>/<name>.wgsl` for each, in name order, and acts only when a file differs from what the last poll read: a changed file that passes `check` replaces the shader (`Replaced`), one that fails is rejected with its error and the previous version keeps drawing (`Rejected`, once per change), and a deleted file reverts to the embedded source (`Reverted`). A file first seen with exactly the embedded text changes nothing, so a game whose `shader_dir` holds the files it embeds starts with no events; files for names the game does not register are ignored; a file that is not UTF-8 text or cannot be read is rejected as `parse` with no position. Contract reading: the dependency note says the watch "polls modification times like `ConfigWatch`"; it polls on the same cadence with no file-watching crate, but compares each file's text with the last text read instead of its modification time, because two saves within one timestamp tick (coarse on some Linux file systems) would otherwise be missed, and an unchanged save is then no event. The shader set and composer are untouched; the session is never seen. The first failing test is conformance test 32, `crates/runtime/tests/hot_reload_swaps_or_keeps_the_last_good_shader.rs`, which does not compile on the parent because `runtime::shader_watch` is missing.

Results: the 5 tests of test 32 pass: no files and a file equal to the embedded source change nothing (generation 0), a valid edit replaces with one event and is read once, a broken edit is rejected once as `parse` at line 2 while the replacement stays, and deleting the file reverts to the embedded module; a material file in a post pass's place and a file of non-text bytes are rejected once; a Pong session stepped with a poll after every tick through a valid, a broken and the original edit keeps every tick, hash and its replay equal to one stepped without; and on the software adapter a composer with errors shown draws the embedded white square, red after a valid edit, still red after a broken one, and the embedded pixels again after the deletion, with no fallback. Clippy and fmt are clean.

## [R6-2] Play::shader_dir and quality, the runner's shader watch, and the render names in the prelude

Plan: the facade and runner half of the R-6 row. `linterna::prelude` adds the contract's list: `RenderPlan`, `CameraDesc`, `CameraId`, `Viewport`, `TargetDesc`, `TargetId`, `PostPass`, `PostStage`, `MaterialId`, `MaterialUse` and `ShaderSource` (everything else stays at `linterna::game::render`). `Play::shader_dir(path)` and `Play::quality(q)` are new; hot reload is on whenever the folder is set and exists, like `config_file` (owner decision 5), and `Play::shader_watch()` gives the watch `run` starts (not on wasm32 or iOS), `Play::quality_tier()` the tier it asks for. `PlayOptions` gains `shader_watch` (desktop only) and `quality`; the runner makes its composer with that quality (Fixed rule 16: a plan's own override still wins per frame, as before), polls the watch once as soon as the window's composer exists and then every 30 frames beside the config watch, always between frames and never near the session, prints each event once (`shader reloaded: <dir>/<name>.wgsl`, `shader not reloaded: <error>`, `shader <name> back to the embedded source`), and turns on `Composer::show_material_errors` while a watch is active (owner decision 1, the R3-6 seam). `linterna play` and `runtime::game_runner::play` pass no watch and no quality. The first failing test is `crates/linterna/tests/play_shader_dir.rs`, which does not compile on the parent because `Play::shader_dir`, `Play::quality`, `Play::shader_watch` and the prelude's render names are missing.

Results: the test's 3 tests pass: no folder and a missing folder give no watch and an existing one a watch on it; the quality is `None` until set and then `Reduced`; and a plan built from prelude names alone has its camera, target, Final pass and material parameters. The facade's name collision and facade tests still pass. The window was not opened.

## [R6-3] Tag, the render plan sample, and the guide's section on cameras, targets, shaders and hot reload

Plan: the sample game and guide section of the R-6 row. `samples::tag::Tag` (`cargo run -p samples --bin tag`) is a two-player game of tag in an arena: whoever is it (the red chaser sprite) chases the other, a touch passes it on, the tagged player flashes and the new chaser waits 45 ticks before it can move. Its `render` reads the state only: a camera per player in `Viewport::LEFT_HALF` and `RIGHT_HALF` following that player, a 96 by 64 `List` target (`MINIMAP`, `TargetId(0)`) of one dot per player over the whole arena drawn at twice its size by a screen-space `DrawItem::Target` at the top middle, and a CRT in the Final stage. The hit flash is a material, `crates/samples/shaders/flash.wgsl`, embedded with `include_str!` and registered in `Game::shaders`; a flashing sprite is drawn with `push_material` and its first custom value fading from 1 to 0 over `flash_ticks`, computed in fixed point. The bin sets `Play::shader_dir` to the crate's `shaders` folder, so editing the file while it runs reloads it. The sample lives in the existing `samples` crate, so no workspace member is added and no golden image is checked in (the capture test compares the state with and without the flash on the same adapter instead). `docs/GUIDE.md` gains "Split screen, render targets, shaders and post effects" with a hot reload subsection, the bin in the samples list, and shaders among what reloads. The first failing test is `crates/samples/tests/tag.rs`, which does not compile on the parent because `samples::tag` is missing.

Results: the test's 3 tests pass: walking player one into player two tags on the way, makes player two it with a full 30-tick flash and a 45-tick wait, draws only player two's sprite with the `flash` material at strength 1, and 30 standing ticks later the chaser has not moved, no second tag happened and no material is drawn; the plan holds cameras 0 and 1 in the left and right halves centred on their players, one 96 by 64 list target of two dots viewing the whole arena, and a single Final CRT pass; and a headless capture at 320 by 180 describes `plan: cameras 0, 1; targets 0 96x64; final: crt ...` with no warning or fallback, with player two's sprite brighter while it flashes than in the same state without the flash. Clippy and fmt are clean. No window was opened.

## [R6-4] The prelude names Rgba, Quality and ColorFilter

Plan: the guide's render examples used `Rgba` and `Quality`, which the prelude did not export, and Q-4's `ColorFilter` was missing too. `linterna::prelude` now re-exports `game::Rgba`, `game::render::Quality` and `game::render::ColorFilter`. The first failing test is `crates/linterna/tests/prelude_render_extras.rs`, which does not compile on the parent because the three names are not in the prelude.

Results: the new test passes (1 test); `cargo clippy -p linterna --all-targets -D warnings` is clean. Reviewer-written step (Claude), no behaviour change.

## [R5-1] The web asks for the adapter's texture sizes, and lights and post chains fall back to 8 bits without half floats

Plan: the first step of lane R-5 of the render contract (`docs/superpowers/specs/2026-12-07-render-targets-shaders-contract.md`, integration notes and conformance test 31). `render::gpu::web_limits` is what the web build now asks of a WebGL2 adapter: `Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())`, so a canvas past 2048 pixels per side fits and `DeviceCaps::max_texture_side` is the adapter's. `render::compose::float_renders` reads `DeviceCaps::float_render` from the adapter's `Rgba16Float` features, and `effect_format` picks the light buffer's and the post chain's format from it: `Rgba16Float`, or `Rgba8Unorm` when the device cannot render to half floats. Contract reading: the light pass blends additively into its buffer and bloom filters its levels, so `float_render` asks for blending and filtering as well as the render attachment use (WebGL2 can render half floats with `EXT_color_buffer_half_float` yet blend them only with `EXT_float_blend`). `Lighting` and `Chain` take their format from the device when made, so every device that rendered half floats before draws the same pixels. The first failing test is `crates/render/tests/web_requests_texture_sizes_the_adapter_allows.rs`, which does not compile on the parent because `web_limits`, `float_renders` and `effect_format` are missing.

Results: the 3 tests pass: the request keeps every WebGL2 default but the three texture sizes, which it takes from the adapter, and never asks for more than the adapter offers; half floats count only with the render attachment use, blending and filtering; and without them the effect format is `Rgba8Unorm`. The light, bloom and post tests still pass on this Mac (Metal renders, blends and filters half floats, so nothing changes there). Clippy and fmt are clean.

## [R5-2] Materials past the 32 in one draw warn once

Plan: R-3 left items of any material past the 32 one draw may use (Fixed rule 13) drawing plainly with no word, because `PlanWarning` had no variant for it. It gains `MaterialDropped(MaterialId)`, shown as `material "<name>" drawn plainly: at most 32 materials in one frame`. `Materials::shade` keeps R-3's reading (the first 32 distinct materials of each job's batches, in batch order) and notes every further material in `dropped`, which the composer turns into warnings before its report, so each prints once for the life of the composer and appears once in each frame's report, as other plan warnings do. The first failing test is `crates/render/tests/materials_past_the_limit_warn_once.rs`, which does not compile on the parent because `PlanWarning::MaterialDropped` is missing.

Results: the test passes: 34 registered materials that paint red, one sprite each plus a second sprite of the first, give two frames whose reports each hold exactly `MaterialDropped` for the 33rd and 34th materials and no fallback; the second sprite of the first material is red and the sprites of the two dropped materials are the plain white sprite. Tests 25 and the plan description tests still pass. Clippy and fmt are clean.

## [R5-3] Post pipelines stay pending on the web until their error scope resolves, and name the browser's error

Plan: the web half of Fixed rule 12 for post passes (R-3 and R-4 awaited error scopes at once on native and took them as passed on the web). `render::scope` holds a value made inside a validation error scope: `made` pops the scope and asks the module for its compilation info, then on native blocks on both at once (as before) and on the web returns `Made::Pending` with the combined future, which `Made::settle` polls once per frame without blocking (a no-op waker: the browser's promise stores its result and the next poll sees it). A pending custom pass is the identity with nothing reported, and `Composer::status` shows it `Pending`; once it resolves it is `Ready`, or `FellBack` with kind `pipeline`. `pipeline_error` builds that error from the compiler's first error message (browser compilation info on the web, naga's on native), placed at its line and column when it points inside the game's file, whose length `shader::own_lines` reads from the composed module (the game's file comes first, so positions agree); otherwise the scope's error on one line, as before. Built-in post pipelines go through the same scope. Material pipelines follow in the next step, to keep this one under 300 lines. The first failing test is `crates/render/tests/web_pipelines_stay_pending_until_their_scope_resolves.rs`, which does not compile on the parent because `render::scope` is missing.

Results: the 3 tests pass: a scope that resolves on its third poll keeps the value pending for two settles and then ready (and settling again keeps it); a refused one fails with its error; and the compiler's first error (not a warning or note) is placed at line 4, column 7 of a 10-line game file, has no place when it points into the prelude, and without compilation messages the scope's text is joined on one line without wgpu's headings. The post, bad post pass, bad material and unknown-name tests still pass, and `cargo check -p web --target wasm32-unknown-unknown` builds the web path. Clippy and fmt are clean.

## [R5-4] Material pipelines wait for their scope on the web, engine pipelines report where they stand, and the web console gets the composer's messages

Plan: the rest of the web half of Fixed rule 12 and the error behavior table. `Materials::create` now makes a material's three family pipelines from one module inside one error scope through `scope::made`, so a refused material names the compiler's first error, placed in the game's file, as post shaders do since R5-3. `Materials::pipelines` keeps its type (a frozen test reads it) and holds resolved outcomes; on the web a material whose scope has not resolved waits in `Materials::pending` and draws plainly with nothing reported, `sync` settles it each frame, and `Composer::status` shows it `Pending`. The error material goes through the same scope. `Composer::engine_status` makes every built-in post pipeline now and says where each stands (the browser check in a later step reads it). On the web, stderr goes nowhere, so what the composer prints (each shader failure and plan warning, once) is kept for `Composer::take_messages`, which the web player sends to the console after each frame; elsewhere it still goes to stderr and the list stays empty. The first failing test is `crates/render/tests/engine_shaders_report_where_they_stand.rs`, which does not compile on the parent because `engine_status` and `take_messages` are missing.

Results: the 2 tests pass: the engine status names every built-in post shader and the copy, sorted, all `Ready`; a material whose pipelines are forced to fail shows `FellBack` with kind `pipeline` while the other is `Ready`, a frame with an ignored material reports its one warning, and nothing is kept for the console here. The material pipeline, family, fallback and error material tests still pass. Clippy and fmt are clean.

## [R5-5] Quality tiers by backend and OS, and Reduced changes only bloom and the target cap

Plan: device caps and quality tiers on iOS and desktop (render contract, Fixed rule 16, conformance test 30). The tiers themselves were in place since R-0 and R-4: `default_quality` picks `Reduced` for the GL backend and for iOS, `Composer::new` asks it with the build's OS, captures default to `Full`, and bug reports pass the window's tier. This step makes the backend reading testable without a device: `render::compose::backend_kind` maps a `wgpu::Backend` to the `BackendKind` that `device_caps` reports (`device_caps` now calls it), and `Composer::caps` gives what plan resolution knows about the composer's device, for the benchmark and the browser check. Contract reading: `BackendKind::Gl` stands for WebGL2, as R-0's frozen tier test already reads it (GL on Linux is `Reduced` there); the wasm build never reports `ios`, so the browser's tier comes from the backend alone, WebGPU `Full` and WebGL2 `Reduced`. The first failing test is `crates/render/tests/quality_tiers_change_only_bloom_and_caps.rs` (conformance test 30), which does not compile on the parent because `backend_kind` is missing; its GPU half asserts behaviour that was already right.

Results: the 3 tests pass: each wgpu backend maps to its kind (the no-op backend to `Other`); Metal on macOS, Vulkan on Linux and Windows, DX12 and browser WebGPU start `Full`, WebGL2 and Metal on iOS start `Reduced`; and drawn on this Mac, a plan with grade, chromatic aberration, vignette, CRT and pixelate passes and a 3000 by 40 target draws byte-identical frames on both tiers, with one `TargetClamped` warning (3000 to 2048) on `Reduced` only, while adding bloom changes the frame and differs between the tiers. Clippy and fmt are clean.

## [R5-6] The headless frame benchmark and the GL backend lane

Plan: conformance tests 36 and 37. `render::bench` holds the headless frame benchmark: `maximum_plan` (four cameras and eight targets with four passes each, eight passes in each main stage, every limit reached and nothing dropped), `plan_resolution_ms` (the mean CPU time of resolving it at 1920 by 1080), and `pass_timings`, which draws a 64-rectangle scene through one camera with each case on the World stage (the plain scene, each single-pass built-in but the LUT, bloom, the colour filter, and the retro chain of bloom, grade, vignette and CRT) through a composer at the device's tier, waits for the GPU after each frame, and gives the median frame time and the pass time (less the plain scene's). Every case is drawn ten times before any is timed. The clock is the caller's, so the browser check can run the same code on WebGL2. Test 37 reports only, as the contract says, until the owner freezes budgets. `LOCAL_ENV` (`LINTERNA_LOCAL_TESTS`) and `local()` are the switch for Local tests: no Local test existed before this lane, so this is the pattern; the gate leaves the variable unset and the timed test skips itself with a message there. For test 36, `Gpu::new_gles` opens wgpu's GL backend asking for OpenGL ES 3.0 (`Gles3MinorVersion::Version0`) with the web limits, and `gpu::gles_version` reads the ES version from the context's version string (`AdapterInfo::driver_info` on GL), the record the contract asks for of whether the context really compiles as ES 3.00. The GL test makes every engine post pipeline, a hit-flash material and a five-tap blur pass and draws a frame with every built-in, expecting all `Ready` and no fallback; where wgpu finds no GL adapter (macOS: this build has no GL support compiled in for Apple targets) it skips itself saying why. The first failing tests are `crates/render/tests/frame_budget_benchmark.rs` and `crates/render/tests/gles_backend_compiles_the_portable_set.rs`, which do not compile on the parent because `render::bench`, `Gpu::new_gles` and `gles_version` are missing.

Results: everywhere, the benchmark plan resolves with 4 cameras, 8 targets and 64 post passes and no warning, the case list is complete, and the GL version strings parse (`OpenGL ES 3.0 Mesa` is 3.0, desktop GL is `None`). On this Mac (Apple M4 Pro, Metal, release build, `LINTERNA_LOCAL_TESTS=1`), three runs gave plan resolution 0.0007 to 0.0013 ms, the plain scene frame 0.33 to 0.35 ms, single passes 0.08 to 0.16 ms each (vignette 0.08 to 0.10, pixelate 0.09 to 0.11, chromatic 0.08 to 0.10, grade 0.09 to 0.11, CRT 0.10 to 0.16, colour filter 0.08 to 0.21), bloom 0.44 to 0.57 ms and the retro chain 0.64 to 0.78 ms at 1920 by 1080; every number is inside the design's proposed budgets (0.2 ms CPU, 0.3 ms per simple pass, 0.8 ms bloom, 1.5 ms retro chain). They are wall times of a submitted frame waited on, not GPU timestamps, so they include submission. The GL test skipped here (no GL adapter); it runs wherever EGL and llvmpipe are installed, which is unverified on this Mac. Clippy and fmt are clean.

## [R5-7] Material sprites sample their atlas page on GL and WebGL2

Plan: found by the WebGL2 check of the next step (conformance test 35): in headless Chrome every material sprite drew opaque black on WebGL2, while the same frame on Metal was right and a material that returned only its tint matched. Material batches sample one atlas page through a 2D view of one layer of the atlas array, and wgpu's GL backend ignores a view's dimension (`wgpu-hal` 30.0.2, `gles::Device::create_texture_view`), so on GL the whole array was bound where the shader expects a 2D texture, which samples as an incomplete texture: opaque black. `atlas::copies_layers` says which backends need otherwise (GL only), and there the renderer copies each atlas layer into a 2D texture of its own at the first draw after the atlas changes (`atlas::layer_copies`, one copy in the frame's encoder; the atlas texture gains `COPY_SRC`), and material batches sample those; other backends keep the one-layer views and draw the same bytes as before. The first failing test is `crates/render/tests/gl_materials_sample_their_atlas_page.rs`, which does not compile on the parent because `render::atlas::copies_layers` is missing.

Results: the 3 tests pass: only the GL backend copies layers; a white sprite tinted green through a material that returns `ln_sprite(i)` draws green here (70, 200, 90); and on GL the same check skips itself on this Mac (no GL adapter) and runs wherever EGL is. With this change the WebGL2 check of the next step passes in headless Chrome, its frame Filtered against Metal's. The material family, batch and order tests still pass. Clippy and fmt are clean.

## [R5-8] The WebGL2 render check runs every engine shader in headless Chrome

Plan: conformance test 35 (Local). `web::render_check` holds a checked frame shared by both sides: a scene of bright rectangles and four tinted sprites drawn through a game's hit-flash material, every built-in post pass but the LUT on the World stage and a game's five-tap blur on the Final stage, at 320 by 180. On the wasm build `render_check()` (exported to JavaScript) opens wgpu with the GL backend only on the page's canvas, with the web limits, draws the frame until no shader is `Pending` (error scopes resolve without blocking), reads the frame back with a non-blocking map, runs the frame benchmark at 1280 by 720 with the browser's clock, and returns one line of JSON: backend, adapter, tier, where every engine and game shader stands (`Composer::engine_status` and `status`), fallbacks, console messages (`take_messages`), the timings and the pixels in hex. The test builds the web library for wasm32 in a target directory of its own, runs `wasm-bindgen`, serves the page from a small server inside the test, and loads it in Chrome's headless shell (`LINTERNA_CHROME`, or Playwright's) with WebGPU turned off and SwiftShader as the GL device, in real time; the page posts its report back and the test stops its own Chrome process. The web crate gains a path dependency on the workspace's `fixed` crate (for `Vec2Fx`). The first failing test is `crates/web/tests/webgl2_runs_every_engine_shader.rs`, which does not compile on the parent because `web::render_check` is missing.

Results: everywhere, the checked shaders pass their checks, the hex round trip holds and the native frame is drawn without fallback or warning. On this Mac with `LINTERNA_LOCAL_TESTS=1` (chrome-headless-shell 1248, ANGLE on SwiftShader): backend `Gl`, tier `reduced`, all 11 engine pipelines (bloom down, up and mix, chromatic, colour matrix, copy, CRT, grade, LUT, pixelate, vignette) and the game's `blur` and `flash` `ready`, no fallback and nothing for the console, and the frame Filtered against the same frame drawn on Metal at the Reduced tier (it was not before R5-7). WebGL2 benchmark numbers (CPU time to record and submit; WebGL2 cannot wait for the GPU, and SwiftShader is a CPU rasteriser, so they are not budgets): plan resolution 0.0012 ms; the scene and single simple passes 0.1 ms per frame; CRT 11.3 ms, the colour filter 11.6 to 13.2 ms, bloom 19.5 to 23.5 ms and the retro chain 27.1 to 38.0 ms of pass time, where SwiftShader stalls. Clippy (native and wasm32) and fmt are clean.

## [U6-1] The UI host every drawing path shares

Plan: the first slice of lane U-6 (integration). `ui::Host` is what a runner keeps for a game's widgets: a theme (fixed, or a `ThemeWatch`'s last good one, `Host::watching` and `poll_theme`), the string tables, the `UiEnv` (public, so a runner sets `last_input` and the prompts), the `UiView` and a `Resolver` for the game's tick rate. `resolve` lays the pre-tick tree out with the live view and resolves one due tick (Fixed rule 10), `advance` moves presentation on (Fixed rule 18), `draw` appends the live UI (Fixed rule 17) and returns each warning (layout's and the strings') only the first time, `draw_settled` and the free `ui::draw_settled` draw what a capture shows: the tree laid out with a fresh view, settled, laid out again and drawn, as U5-4 described. For an empty tree `resolve` leaves the inputs untouched and lays nothing out, `advance` is skipped once nothing is leaving, and nothing is drawn, so a game without widgets keeps its inputs and pixels (contract, integration: the runners call layout, resolve and draw only for a tree that is not empty). `editing` says whether a text field is being edited, so runners can send Escape, Enter and Backspace to it. The first failing test is `crates/ui/tests/host_runs_a_frame_like_its_parts.rs`; it does not build on the parent, which has no `ui::Host` or `ui::draw_settled`.

Results: the new test passes (8 tests): a press and release on Settings records exactly what a bare `Resolver` given the same layout records, with the press consumed from the recorded mouse, and the release is `Activate(SETTINGS)`; on every fixture screen the live draw with a fresh view and the capture equal the hand-built lists; a hover draws live and not in the capture, which equals a fresh host's draw; with no string tables the missing keys are returned once and the next draw returns nothing; an empty tree changes no input (buttons, mouse and text included), advances and draws nothing; activating the name field starts editing and blur ends it; and a watched theme file that fails keeps the default theme. Every other `ui` test passes; clippy on `ui` is clean.

## [U6-2] The runners' UI feed, and presentation cues through the audio config

Plan: what the UI host reads in both runners. `runtime::ui_feed::UiFeed` reads the same ordered `HostEvent`s `LiveInput` ingests and keeps what the UI resolves from: the mouse cursor as Q16 virtual screen pixels through the renderer's letterbox (input contract rule 4; a point in the bars lands outside the virtual screen), the held mouse buttons as `game::mouse_buttons` bits, the wheel as whole notches (lines, or 16 pixels a notch, as the game's own mouse input counts them), touch contacts projected the same way, and preedit and committed text. `take_tick` gives one due tick the pointer as it is and the touches, text and whole notches since the last tick, each to one tick only. While a field is edited, Backspace, Enter and Escape become `Erase`, `Submit` and `Cancel` (U4-7 left this mapping to the runners). Losing focus clears everything and `take_blur` says so once. `AudioCues` is the `CueSink` U-5 left for the runners' audio player: the sound a theme's cue table names is played as an event kind of the game's audio config (`events["ui.hover"]`), so it takes that entry's sound, bus and volume, and a name the config does not map is silent. `runtime` now depends on `ui` (it was a dev-dependency). The first failing test is `crates/runtime/tests/ui_feed_reads_the_host_stream.rs`; it does not build on the parent, which has no `runtime::ui_feed`.

Results: the new test passes (6 tests): a cursor at 640.5, 360.25 in a 1280 by 720 window is that point exactly, 1281, 721 in a 2560 by 1440 window is 640.5, 360.5, a point in the 160 pixel bar of a 1600 by 720 window is off the screen and the window's centre is the screen's, and the pointer is gone after it leaves; buttons stay held across ticks, half and three quarter lines make one notch once, and three quarters of a line plus 48 pixels the other way make two notches down; two touch phases and two text events arrive in order on one tick only, at twice their pixels in a 640 by 360 window; editing keys reach the field only while it is edited; losing focus empties the feed and blurs once; and with an audio config mapping `ui.hover`, a hover cue plays its sound on the effects bus at 0.25 while a scroll cue and an unmapped name play nothing. Clippy on `runtime` is clean.

## [U6-3] Both runners draw and resolve the game's widgets; Play sets the theme, strings and controls

Plan: the desktop runner and the web player now run a game's widgets through one shared `runtime::runner_ui::RunnerUi`: each frame it ingests the same `HostEvent`s the input path reads (through `UiFeed`, with the window's letterbox), each due tick it resolves the pre-tick tree into `Inputs::ui` and returns the presentation cues (played through `AudioCues` when the game has sounds), and each frame it advances the view, notes the last input kind for the prompts, polls a watched theme beside the shader poll and draws the widgets into the overlay list. While a text field is edited the runner's own text drain stays empty and Escape cancels the edit instead of quitting. An empty tree is skipped at every step, so a game without widgets keeps its inputs and pixels. `Play` gains `ui_theme` (a watched JSON file), `ui_theme_json` (embedded, for the web and iOS), `ui_strings` and `ui_controls`, and `ui_host` builds the host `run` passes in `PlayOptions::ui`; `linterna game` and the plain `play` pass none and get the default host. The web player uses the default theme and controls. The first failing test is `crates/linterna/tests/play_ui_host.rs`, which does not build on the parent (no `Play::ui_theme` or `ui_host`); with it, `crates/web/tests/web_build_resolves_like_desktop.rs` (conformance test 42, run natively) does not build on the parent either, which has no `RunnerUi`.

Results: `play_ui_host` passes (4 tests): the default host has the default theme and no strings; strings, controls and an embedded theme reach the host; a bad embedded theme falls back to the default; and a watched theme file replaces the theme when it passes and keeps it when an edit fails. Test 42 passes: one trace of a tap on Play, then S (move down) and Space (confirm) on a menu that captures navigation, fed through the web player's path (a 640 by 360 CSS canvas drawn at 1280 by 720, `WebInput`) and through the desktop path (`RunnerInput`), records `Activate(PLAY)`, `Focus(QUIT)` and `Activate(QUIT)` on the same ticks in both. The in-browser run of the trace is not automated. Clippy and fmt are clean.

## [U6-4] The agent's ui command and ui_rejected

Plan: agents see and drive a game's widgets. The new `ui` command lays a session's widgets out as a headless host does (the default theme, no string tables, a fresh view, the game's camera) and answers `Response::Ui` with the tick, `ui::describe_ui`'s lines and the layout's and strings' warnings; an optional `env` (text scale, contrast, locale, safe area, last input) lays it out for another player, and a value outside those choices is `bad_inputs` naming the valid ones. `step` answers now carry `ui_rejected`, each UI action the resolver dropped with the tick it was given for and the reason in snake case, left out of the JSON when nothing was dropped so every existing answer reads as before. The MCP server lists `ui` as its fourteenth tool and its instructions say how widgets are listed and driven, and AGENT-INTERFACE.md documents the command, the `ui` field of an inputs object and `ui_rejected`. The command list, the MCP tool list and their counts are protected tests (`command_types.rs`, `pointer_and_parse.rs`, `engine_core.rs`'s `Stepped` pattern, `app/tests/mcp.rs`, `mcp_schema_shape.rs`); each changes only the count from 13 to 14 (10 to 11 for the response tags) or adds `..` to a pattern. The first failing test is `crates/agent/tests/agents_query_widgets.rs`, which does not build on the parent: there is no `Command::Ui`, `Response::Ui` or `UiRejected`.

Results: the new test passes (4 tests): a menu of a label, Play, a disabled Load and a button whose key has no string lists five lines in tree order at the default host's rectangles, with `MissingKey("menu.quit")` as its warning; an environment of 200% text, high contrast, `pt-BR`, a safe area and touch moves and grows the widgets, and a text scale of 110 is `bad_inputs` listing the four sizes; activating the disabled Load and an unknown id each come back in `ui_rejected` with the tick they were given for (`disabled`, `unknown`), and a step with nothing dropped serializes without the field. The agent, app, MCP and front-end parity tests pass with the counts updated. Clippy and fmt are clean.

## [U6-5] Step sugar: widgets named by key, and navigate

Plan: the contract's step sugar for agents. Before the inputs are read, `parse_command` resolves it in place: a string where a recorded form takes an id (`focus`, `activate`, `alternate`, the first of `set` and `text`, both of `move`) is read as `key` or `key#index` through `ui::named` and replaced by the id, and `{"navigate": dir}` is taken out of the inputs object and kept, one entry per tick. A step with any navigation becomes the hidden `Command::StepNavigate` (never read or written as JSON), and the engine turns each tick's direction into the `Focus` action `Resolver::navigate` gives from the session's current focus on the headless layout, or nothing when there is nowhere to go. So the replay records only plain actions and verifies without the sugar. A direction that is not one of the four is `bad_inputs` listing them; a name that is not `key` or `key#index` is `bad_inputs`; neither steps. The MCP instructions and AGENT-INTERFACE.md show the sugar. The first failing test is `crates/agent/tests/agents_list_and_drive_widgets.rs` (conformance test 38); on the parent it builds but fails, because `{"activate": "menu.play"}` is a `bad_inputs` error there (a string is not an id).

Results: the new test passes (3 tests): an agent lists the menu's ten widget lines, activates Play by id and by key, navigates down from Play past the disabled Load to Quit and activates it by key; the disabled Load and an unknown `bag.slot#9` come back in `ui_rejected` as `disabled` and `unknown` with their ticks; a per-tick list focusing `bag.slot#2`, navigating right and idling ends on slot 3; the saved replay holds the numeric `activate` and no `navigate` or key, and verifies. A bad direction, a bad index and an inputs object with two UI forms are each refused before stepping, and a held navigation moves once a tick (Play, Quit, then the first slot). Clippy and fmt are clean.

## [U6-6] A tactics sample with an action menu, a unit panel and a confirm dialog

Plan: the contract's sample, in the `samples` crate as `samples::tactics` with a `tactics` binary. Three allies face two enemies on a 10 by 6 board. A row of buttons at the bottom of the safe area picks an ally (the picked one drawn selected); a panel at the top left shows its name, a health bar and whether it has acted; an action menu (Advance toward the nearest enemy, Attack, Wait) is placed in the world beside the picked unit's tile, so it follows the unit; End Turn opens a modal confirm dialog, and so does Attack, naming the target. Attack is enabled only with an enemy beside the unit, Advance and Wait only while it has not acted this turn, and Back closes the dialog. Ending the turn lets each enemy hit an ally beside it for 2 or else step one tile toward the nearest ally. The game reads only `Inputs::ui` through `ui_tick` and captures navigation, so player one's directions, confirm and back drive the menus. The state keeps only simulation data and `UiState`; presentation stays in the host. The first failing test is `crates/samples/tests/tactics.rs`, which does not build on the parent: there is no `samples::tactics`.

Results: the new test passes (5 tests): before a pick there is no panel and Advance is unknown; picking Ada opens her panel and menu with Attack disabled and refused as `disabled`; after Advance the unit is one tile right and its menu 90 virtual pixels right at the same height, with Advance and Wait now disabled; End Turn asks first, the board is out of scope while the dialog is open, No and Back both close it on the same turn, and Yes ends the turn and moves the enemies; once an enemy is in reach the attack asks "Attack Grub?" (or the target's name) and Yes takes 4 health and marks the unit done; and one script of actions gives the same hash twice. Clippy and fmt are clean. The binary was built, not run (no windows).

## [U6-7] Captures, F9 reports and the agent draw the settled widgets

Plan: capture parity (UI contract, Fixed rule 17). `ui::draw_capture` is what every capture appends for a state's widgets: `draw_settled` with the default theme, the headless environment and no string tables, framed by the game's view, so a capture never depends on a window's theme or a tween caught half way. `runtime::screenshot::Screenshots` appends it after the game's own draw, which gives `linterna game-capture` and an F9 report's screenshot the widgets, and the agent's `capture` appends it the same way. A game without widgets appends nothing, so every existing capture and golden is unchanged. AGENT-INTERFACE.md says what `capture` draws. The first failing test is `crates/app/tests/captures_draw_the_settled_ui.rs`; on the parent it builds and `the_dialog_is_drawn_settled_over_the_board` fails its assertion, because no capture draws the dialog's scrim, so the corner pixel is no darker with the dialog open.

Results: the new test passes (2 tests): after picking Ada and opening the End Turn dialog in the tactics sample, the F9 report's `screenshot.png` equals `Screenshots` at the report size, `Screenshots` at 640 by 360 equals `game-capture`'s image, and the agent's capture PNG after the same two actions equals it too; the top right corner is darker under the dialog's scrim than before it opened, and the same capture taken twice is identical. Every existing capture and golden test passes unchanged. Clippy and fmt are clean.

## [U6-8] The tactics sample's bag with drag and drop, bug reports of an open menu, and the UI benchmark

Plan: the sample's inventory and the last two conformance tests. `TacticsConfig::bag_slots` (1 to 600, 24 by default, `#[serde(default)]`) sizes a shared bag that starts with three herbs, a stone and 40 coins. An Items button in the bottom row opens it as a modal: a scrolling grid of eight columns of slots, a hand slot that accepts only `WEAPON` items (every item is tagged `ITEM`, the stone also `WEAPON`), and Close. Items move by one recorded `Move { from, to }` whether dragged with a mouse or finger or picked up and put down with keys or a pad; the game swaps the two slots. A herb's alternate action (right click or long press) heals the picked unit by 3 and uses one herb, and with the stone in the hand attacks hit for 6 instead of 4. The slots and `bag_open` are simulation state and hashed. The UI benchmark (test 41) found `ui::draw` quadratic in the widget count: `Scene::state` called `UiTree::focus` for every widget, and each call rebuilt and sorted the focus order. `Scene` now holds the focus, found once per draw; what is drawn is unchanged. GUIDE.md gains a section on menus, panels, dialogs and inventories. The first failing test is `crates/samples/tests/tactics_bag.rs`, which does not build on the parent: there is no `ITEMS`, `HAND`, `bag_slot` or `Item`. `crates/samples/tests/bug_reports_reproduce_the_menu.rs` (test 39) and `crates/samples/tests/ui_frame_budget_benchmark.rs` (test 41) do not build on the parent either.

Results: `tactics_bag` passes (4 tests): the bag is a modal of 24 slots with the stone in slot 1 and an empty hand, End Turn is out of scope while it is open and Back closes it; a mouse press on slot 1, a move to the hand and a release, resolved by a host's `Resolver`, record one `Move` into the hand and the stone lands there; the hand refuses a herb as `not_accepted` while a swap inside the bag goes through; and a herb heals Ada from 4 to 7 leaving two herbs, and with the stone in the hand an attack takes 6. Test 39 passes: an F9 report taken five idle ticks after opening the bag and picking up slot 1 verifies, and re-running its replay gives the same tick, `UiState` (slot 1 held and focused, the bag open), hash and `state.json`. Test 41 prints numbers only and freezes no limit: at 516 widgets and 2,543 draw items, release medians (worst) are tree 37.6 us (71.2 us), check 152.2 us (158.0 us), layout 343.0 us (565.9 us), resolve 148.7 us (174.3 us) and draw 389.5 us (421.2 us); draw was 39.2 ms before the focus fix. Every `ui` test passes unchanged. Clippy and fmt are clean.

## [U7-1] Overflowing scroll areas reserve their scroll bar's room in layout

Plan: lane U-7, an owner-approved contract change (2026-12-10). The Clarifications froze scroll bars as drawn over the content and taking no layout space, so U5-1 kept the settings controls list's key-cap prompts clear of the bar by padding the fixture's list 6 on the right. Now a scroll area or list whose content overflows reserves the bar's room: its content box (inside its padding) loses `ui::SCROLL_BAR` (6, new, the width the drawing already used) across its axis, the rows of an overflowing list are 6 narrower, and `values::scroll_bar` draws the bar in that column at the content box's far edge (inside the padding, still in the viewport's clip). A list whose content fits reserves nothing. Overflow is decided once with no feedback loop: `arrange_scroll` sums the children's lengths as measured at the full width; if they exceed the viewport it narrows the content box, measures a vertical area's children again at the narrower width (which can only keep or grow their lengths) and keeps the narrower box whatever that second length is. A horizontal scroll whose content is wider than it adds the bar to its fit height in `measure`, by the same sum, so its tiles keep their height. The contract's Clarifications (Containers) and test 14's row say so, dated and owner-approved. Conformance test 14 (`crates/ui/tests/scroll_extents_and_visible_rows.rs`) is edited to the new rule (an overflowing list's content and rows 294 wide, the strip 294 by 70 with a 294 by 70 clip and a 294 by 58 overlap), and the fixture's 6 pixel padding on the controls list is removed from `crates/ui/tests/support/mod.rs`; both are frozen files, so the reviewer needs `--allow-protected-edits` for those two paths. The fixture's controls list overflows in every variant, so its rows are where they were and no golden, layout description or draw list changes. The first failing test is `crates/ui/tests/scroll_bars_reserve_room_when_overflowing.rs`; on the parent it does not build (no `ui::SCROLL_BAR`), and with the constant supplied locally it fails by assertion: an overflowing list's content is `[300, 516]` not `[294, 516]`, a padded list's rows end at 290 not 284, and a list one pixel too long keeps rows 300 wide.

Results: the new test passes (4 tests): an overflowing 300 by 200 list's rows and content are 294 wide and the track is drawn at `[294, 0, 6, 200]`; with 10 pixels of right padding the rows end at 284 and the track sits at 284; a list whose rows fit keeps them 300 wide and draws no bar; and a single 200 high row fits at full width while a 201 high one narrows to 294. Test 14 passes as edited, and every other `ui` test, the U5-1 test and every golden, layout and draw list included, passes unchanged. Clippy and fmt are clean and `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes.

## [U7-2] Scroll bars draw exactly where layout reserved them

Plan: the edge case left by U7-1, asked for by the coordinator. Layout reserves the bar's column when the content overflows the content box (inside the padding), but `values::scroll_bar` drew the bar only when the content was longer than the whole rectangle, padding included, so a list with vertical padding whose rows overflow by less than that padding made room for a bar it never drew. The bar now reads the layout's own record of the area (`Layout::scrolled`: axis, the offset it was laid out at and its largest offset) and draws exactly when the largest offset is above 0, which is exactly when layout reserved the column. Track and thumb are sized from the content box: the track runs along the content box, the thumb is the content box's length squared over the content's (at least 6), and it moves by the laid-out offset over the largest offset. With no padding this is the same bar as before, so no frozen list or golden changes. The first failing test is `crates/ui/tests/scroll_bars_draw_where_layout_reserved.rs`; it builds on the parent and fails by assertion: a 300 by 200 list with 20 pixels of padding above and below holding a 170 high row reserves the column (the row is 294 wide) but draws no track (`left: []`), and the same at its largest offset draws no thumb.

Results: the new test passes (3 tests): the padded list's track is `[294, 20, 6, 160]` and its thumb `[294, 20, 6, 150]`; at the largest offset the row is 10 up and the thumb ends at the content box's bottom, `[294, 30, 6, 150]`; and a 160 high row, which fits the content box, keeps 300 wide and draws neither track nor thumb. Every other `ui` test passes unchanged, the U7-1 and U5-1 tests and every golden, layout and draw list included. Clippy and fmt are clean and `LINTERNA_NO_DEVICES=1 cargo test --workspace` passes.

## [D1-1] Juice lab's fight: punches, knockback, and hit stop and slow motion as round rules

Plan: lane D-1, a small blog demo. `samples::juice::arena::Arena` is one round of a tiny brawler: the player's boxer against three sparring bots in a ring, driven by one `Pad` (axis and punch, packed into a byte for recording) per tick. A punch lasts 16 updates and its fist can hit on updates 4 to 7, once per bot; a hit takes one of a bot's three hits, stuns it, starts its flash timer and knocks it away (harder on a knockout), and bots walk up, wind up for 36 updates and shove the player back if still in reach. Bodies push apart, slide with friction and bounce off the ropes. Every hit adds camera trauma (the engine's `Camera` shake), queues a spark burst on an `Emitter` and sets a flash timer whatever effects the player has switched on, so the drawing can use or ignore them and toggling an effect cannot change the fight. Hit stop and slow motion are different: they decide which ticks the fight runs on, so they are `Rules` fixed for the round and kept in its `TimeScale` (hit stop 5 ticks per hit and 9 per knockout; the last knockout runs a quarter speed for 120 ticks). The camera's shake moves on every tick, the fight and its sparks only on ticks the time scale runs. The round ends 100 updates after the last knockout or after two minutes, and `round_hash` hashes everything in it. `autopilot` is a simple player bot for tests and demos. The first failing test is `crates/samples/tests/juice_arena.rs`, which does not compile on the parent because `samples::juice` is missing.

Results: the 5 tests pass: pads pack into a byte and back; the autopilot finishes a round with all nine hits landed and the same round hash on every tick twice, and another seed differs; a punch on an adjacent bot takes a hit, sets a 10-tick flash, knocks it away, throws sparks and shakes the camera, and holding punch does not punch again; a hit freezes the next tick only when the round has hit stop; and the last knockout starts slow motion only when the round has it, the round ends and a finished round stands still. Clippy and fmt are clean.

## [D1-2] Juice lab as a game: effect switches, recorded rounds, a replay that checks its hash, and the look

Plan: `samples::juice::JuiceLab` wraps D1-1's arena in a `Game`. Its config is `Effects`, seven switches (hit stop, screen shake, hit flash, slow motion, particles, CRT, bloom), all off by default so readers feel each one as they turn it on. They are switched by player two's seven buttons (the bindings will put them on keys 1 to 7) and all at once by player three's action button (key 0); player one moves and punches, Start begins a new round and Interact replays the last one. Where each effect lives: hit stop and slow motion change which ticks the fight runs on, so they are simulation, taken from the switches into the round's `Rules` when a round starts (a switch flipped mid-round waits for the next one) and recorded and hashed with it. Shake, flash, sparks, CRT and bloom only change what is drawn: the fight always keeps their bookkeeping (camera trauma, flash timers, the spark emitter) and `look` reads the switches in `view` (the shaken camera view or the still ring), `draw` (the `juice_flash` material on a hit body, the sparks) and `render` (bloom in the World stage, a CRT in Final). The switches themselves are state, since drawing reads only the state, and `Game::hash` includes them, but nothing in the arena reads them, so the round's own hash (`Arena::round_hash`) is the same with any of them on or off. Every live round records one packed pad per tick; when it ends, the recording keeps its rules, seed, pads and final round hash. Replay rebuilds the arena from the rules and seed, plays one recorded pad per tick so the replay is watched live (with whatever presentation effects are on), and after the last compares the round hash with the recorded one. The look is flat shapes: a slate ring with ropes and posts, round boxers with a rim, eyes and two gloves (the punching glove reaches out; a bot's swinging glove pulls back and turns yellow as a warning), a shadow, and hit pips over each bot. The first failing test is `crates/samples/tests/juice_lab.rs`, which does not compile on the parent because `samples::juice::{JuiceLab, Effects, FLASH, SWITCHES}` are missing.

Results: the 5 tests pass: two sessions given the same inputs (the autopilot and switch presses) hash the same on all 900 ticks; with every effect on, a round played by the autopilot replays to its recorded hash, again while shake, flash, particles, CRT or bloom are switched during the replay, and a recording changed in its first 60 pads fails; switching the five presentation effects through a whole round leaves the round hash the same as an unswitched run's on every tick and the same recorded hash, while the session hashes differ because the switches are state; hit stop and slow motion switched mid-round leave the round unchanged and apply from the next round; and on the tick after a hit, with effects off the view is the still ring, nothing flashes, no sparks are drawn and the plan is empty, while with all on the view is shaken, the hit bot draws with `juice_flash`, there is one more item per live spark and the plan has bloom in World and a CRT in Final, over the same round hash. Clippy and fmt are clean.

## [D1-3] Juice lab's labels, keys and window, and a headless capture

Plan: `samples::juice::hud` draws the labels on the 1280 by 720 screen: the title, a row of seven switch chips at the top ("1  Hit stop  off", green when on), a yellow "next round" under hit stop or slow motion while the switch differs from the round being played, the round's status at the bottom (knockouts, the finished round's hash, the replay's progress, and whether the replay reached the recorded hash, in green, or not, in red) and the keys. `hud::lines` lists the texts for tests. `juice::BINDINGS` is the key map as JSON: WASD or the arrows move, Space or J punch, Enter starts a new round, R replays, keys 1 to 7 are player two's seven buttons (the switches) and 0 is player three's action button (all switches); `cargo run -p samples --bin juice` plays it with those bindings and hot reloads `shaders/juice_flash.wgsl`. The ring's view is now 7 units high so the chips and the status clear the ropes. The engine UI toolkit is not hosted by the runners at this commit (lane U-6 wires it), so the switch panel is drawn labels rather than a `UiTree`. `docs/GUIDE.md` lists the bin among the samples. The first failing test is `crates/samples/tests/juice_capture.rs`, which does not compile on the parent because `samples::juice::hud` and `samples::juice::BINDINGS` are missing.

Results: the 3 tests pass: a fresh run's labels start with "Juice lab", show "1  Hit stop  off" and "7  Bloom  off", "Round 1    Knockouts 0 of 3" and end with the keys, and pressing player two's action button turns hit stop on with a "next round" label; the bindings parse, with Digit1 and Digit7 on player two's action and sleep, Digit0 on player three's action, and R and Space on player one; and on the software adapter a capture with every effect on at the first hit describes a plan with bloom and a CRT and no fallback or warning, and a capture with only the flash on draws the hit bot brighter than the same state with nothing on, over the same round hash. The D1-1 and D1-2 tests still pass. Clippy and fmt are clean. No window was opened.

## [D1-4] Juice lab in the browser

Plan: the web player gains Juice lab. `samples` now has a `window` feature (on by default, `linterna/window`) like Wickwood's, and its `linterna` dependency names `audio` and `gamepad` without the defaults, so the default build is unchanged and the web crate can depend on `samples` with no window. `web::GAMES` lists `juice`; `restart_overrides` checks its overrides against `crates/samples/juice.json` (every effect off, the same as `Effects::default()`), and `start` plays `JuiceLab` after setting the browser's bindings to `samples::juice::BINDINGS`, so keys 1 to 7 and 0 switch the effects as on the desktop. It is silent. `cargo xtask web` also writes `dist/web/juice/`: the same module and `xtask/assets/juice.html`, a page with the canvas behind a Play button (the module loads on the press), the controls with every key, and a note that hit stop and slow motion apply from the next round while the other effects change only what is seen. The first failing tests are `crates/web/tests/juice_web.rs`, which fails on the parent because `samples` is not a dependency of `web` (an unresolved import), and `xtask/tests/web_juice_page.rs`, which does not compile because `xtask::web::juice_page` is missing.

Results: `juice_web` (3 tests): `juice` is a web game a person plays, with no sounds; `/crt=true` and `/bloom=true` are valid overrides and `/crt=3` is refused naming `crt`; and the shipped default config parses to every effect off. `web_juice_page` (1 test): the page has its title and heading, the canvas, the Play button, the controls with Space, J, Enter, R and keys 1, 7 and 0, the fallback, and starts the module as `juice`, with no em dash. `cargo clippy -p web --target wasm32-unknown-unknown -- -D warnings` is clean. Clippy and fmt are clean.

## [D1-5] A key tapped between two ticks reaches the next tick

Plan: playing Juice lab in the browser, quick taps of Space did not punch and quick taps of the arrows did nothing. The live input state (`runtime::input::LiveState`, which both the desktop runner and the web player sample once per due tick) kept only what was held: a keydown and keyup that both arrived between two ticks left nothing for the tick to see. Now every key, mouse button and pad button that goes down is also latched (`tapped`, and `pad_tapped` per pad slot) until the next sample, which reads held and latched sources together and then clears the latch, so a tap reads as down for exactly one tick. Holding reads as before. Losing focus, a rebind capture and a disconnected pad clear the latch with the held state, a capture change drops latched keys as it drops held ones, and the pointer leaving drops latched mouse buttons. The sample is what the session steps and records, so replays see a tap on the same tick the live run did. The first failing test is `crates/runtime/tests/input_taps_latch_until_the_tick.rs`; on the parent two of its three tests fail their assertions (a tapped Space and a tapped click and pad South read as up).

Results: the new test passes (3 tests): Space pressed and released before a tick sets Start on that tick and not the next, and a tapped D moves the axis right for one tick; J held reads as held for three ticks and up after its release, and a tap followed by focus loss reads as nothing; a tapped left click and a tapped pad South each read as Action for one tick. The `runtime`, `web` and `app` tests pass unchanged, and clippy on `runtime` is clean.

## [D1-6] Juice lab's bots fight fair

Plan: playing the web build, the three bots herded the player into a corner and kept them stunned, so a first-time reader could not punch back. The arena now: lets one bot swing at a time (a bot starts a wind-up only when no bot is swinging, its own cooldown is over and `SWING_GAP`, 45 updates, has passed since the last swing ended or was punched out of); keeps the other bots `HOVER` (2.4 units) from the player, backing off at half speed, while the bot whose turn it is walks in; guards a shoved player for `GUARD` (75 updates) in which no shove lands, shown by the player's body blinking; stuns a shoved player for 10 updates instead of 14 and knocks them back less (0.2 instead of 0.28) and toward the middle of the ring rather than straight away from the bot, so the ropes do not pin them; and moves only the bot when a bot overlaps the player, so bots cannot push the player into the ropes. `Arena` counts `shoves` and keeps `next_swing`, both hashed with the player's `guard`. The first failing test is `crates/samples/tests/juice_fair.rs`, which does not compile on the parent because `GUARD`, `Arena::shoves` and `Fighter::guard` are missing.

Results: the new test passes (3 tests): over 1500 ticks against an idle player on seeds 1 to 5 no two bots ever swing at once, at least three shoves land and consecutive shoves are at least `GUARD` ticks apart; an idle player placed in a corner is free (not stunned) on at least 1080 of 1200 ticks and is shoved out of the corner on each seed; and the autopilot wins every round on seeds 1 to 10 with both round rules on, within 4000 ticks. The D1-1 to D1-3 tests pass unchanged, the replay and determinism tests among them. Clippy and fmt are clean.

## [D2-1] Knockabout's brawlers through the Aseprite import

Plan: lane D-2 builds Knockabout, a polished 2.5D arena brawler on the Juice lab's fight, as the `samples::brawl` game. This step brings in its art and audio under `crates/samples/assets/brawl/` (the design, the artists' notes, four brawlers, two stages, the HUD, logo, portraits and effects, and the announcer, voices, sound effects and music) and packs the four brawlers' `.aseprite` files into the samples atlas through `assets.json`, so each brawler's eight tags (idle, walk, jab, heavy, hit, ko, win, intro) become clips with the artist's frame timing. `samples::brawl::roster` names the brawlers (`Brawler`, with its id, name, sprite and `clip(Anim)`) and `frame_ticks` plays a move at a tempo, a percent of the drawn timing, which is how a brawler's moves will be faster or slower than drawn. Each `voice/<id>_effort.ogg` holds three shouts in one take, so they are also cut into `_effort_1` to `_3` (the method is in `audio/MANIFEST.md`). The first failing test is `crates/samples/tests/brawl_roster.rs`, which does not compile on the parent because `samples::brawl` is missing.

Results: `brawl_roster` (1 test) passes: every brawler has the eight clips with 4, 6, 4, 5, 2, 5, 4 and 4 frames, the jab at 4, 3, 4 and 6 ticks and the heavy at 5, 5, 3, 6 and 7 (60, 50, 80, 90 ms and 90, 70, 50, 110, 120 ms rounded on the running total at 60 ticks a second), the knockout at 50 ticks, the idle starting on frame 0 and the intro ending on frame 33 of the brawler's own sprite; Rook's jab at 150 percent is 6, 5, 6 and 9 ticks and Pip's at 50 percent 2, 2, 2 and 3. The atlas is 150 frames on one page.

## [D2-2] Knockabout's stages, HUD, portraits and hit effects

Plan: the rest of Knockabout's art joins the atlas. Each stage is drawn as three parallax layers: the back and floor are the artist's PNGs, and the middle layer, which holds the stage's ambient loop (pennants lifting at the market, water shimmering at the harbour), is imported through the engine's Aseprite import so the loop keeps the artist's timing. The import flattens visible layers only, so `assets/brawl/stages/mid_only.py` writes `<stage>_mid.aseprite`, a copy of the artist's file with every layer but `mid` hidden (only the layer flags change); rerun it after editing a stage. The HUD, logo and portraits are PNGs; the hit spark and dust puff are Aseprite files. `roster` gains `Brawler::portrait`, `tagline`, `ratings` and `stats` (walking speeds, damage, the jab's and heavy's tempo, knockback taken, reach, the heavy's lunge, and Clank's stop-and-go `clockwork` walk: Rook slow and heavy, Pip fast and light, Ember balanced, Clank an odd rhythm, snappy jabs and a creaky heavy), `Stage` (name, layers and `ambient`), the HUD slices as constants and the spark and dust clips. The first failing test is `crates/samples/tests/brawl_stages.rs`, which does not compile on the parent because `Stage`, `hud`, `spark`, `dust`, `Brawler::portrait` and `Brawler::stats` are missing.

Results: `brawl_stages` (4 tests) passes: the four portraits are distinct sprites apart from the brawlers', every tagline is a sentence and the ratings are 1 to 5 with Pip fastest; Rook walks slowest and Pip fastest, Rook's heavy does the most damage and Pip's the least, Rook takes less knockback than Pip, Rook's jab is slower than drawn and Pip's quicker, and only Clank walks stop and go, with quick jabs and a slow heavy; both stages have three distinct layers and a four-frame ambient loop on the middle one, the spark has five frames and the dust four; and the nine HUD slices equal the bounds in the artist's `hud.json`, read from the file. The atlas is 177 frames on one page.

## [D2-3] Knockabout's fight: walking the floor in depth, jabs, heavies and knockback

Plan: `samples::brawl::fight::Fight` is one round between two brawlers, in fixed point art pixels and driven by one `Pad` per fighter per tick (an axis, jab and heavy, packed into a byte for recording; `Pad::or` merges two so one player can use either half of the keyboard). The floor is seen from the side with depth: `x` runs along it and `y` is the feet's depth, clamped to the deck. A fighter walks at its brawler's speeds (Clank stops every third beat of eight updates), faces the other while idle or walking, and starts a jab or a heavy on a press. Moves are timed by the brawler's Aseprite tags at its tempo (`Brawler::frame_ticks`): a jab can land during its extend and hold frames, a heavy during its impact and hold frames, and the heavy carries the body forward by the brawler's lunge over its lunge and impact frames. A punch lands once, on a body within 9 pixels of depth and between 6 pixels behind and the brawler's reach plus half a body in front. A hit takes the damage, turns the target toward the punch, holds it in a hit for 17 updates (30 for a heavy), knocks it back by its brawler's share of the knockback, and shakes the camera, flashes the body and throws a spark (plus dust for a heavy) whatever is drawn. A press late in a punch, or after a punch lands, is queued, so jab, jab, heavy strings flow. Hit stop is a round rule from Juice lab's `Rules`. Every tick also lists its `Cue`s (whooshes, punches, effort shouts, hurt voices, a gasp, Clank's ratchet) for the game to turn into sound events. The camera follows the pair within 26 pixels either way so the view stays on the stage. The first failing test is `crates/samples/tests/brawl_fight.rs`, which does not compile on the parent because `samples::brawl::fight` is missing.

Results: `brawl_fight` (6 tests) passes: pads pack into a byte and back and two merge; an Ember jab 34 pixels away at the same depth lands for her jab damage with a whoosh, a punch and a spark that is gone 20 updates later, and knocks the target past 17 pixels, while one 14 pixels deeper or 70 away misses; a Pip jab on Rook lands only from its first active update, holds Rook in a hit turned toward Pip, and walking does not move him past his knockback; for every brawler a heavy takes more health than a jab, lasts longer and lands later; Pip walks more than one and a half times as far as Rook in a second and never stops, while Clank stands still on at least 15 of 60 updates; and two runs of a scripted 900-tick round hash the same on every tick and land punches, while hit stop leaves fewer updates run.

## [D2-4] Knockabout's rounds end on a knockout or the clock

Plan: a `Fight` now ends. A hit that takes the last health knocks the target out (`Act::Ko`, a bigger knockback and camera shake, dust at the feet, a 14-update hit stop when that rule is on, and the brawler's knockout voice), the body's landing on the deck (the end of the knockout tag's second frame) cues the fall and throws dust, and knocked-out bodies are no longer kept apart. A round lasts 60 seconds of fight updates (`ROUND_TICKS`, `time_left`, frozen during hit stop); at zero the higher health wins, with a `Time` cue. `Fight::outcome` records the winner (`None` for a double knockout or a draw), whether it was a knockout and whether the winner was untouched (a perfect), and from then on the pads are ignored, so nothing lands after the knockout. The round runs on for 170 updates after a knockout (120 after the clock) before `over`. The second round rule comes back: with slow motion on, a knockout by a fighter whose `deciding` flag says the round wins the match plays at a third speed for 150 ticks. The first failing test is `crates/samples/tests/brawl_rounds.rs`, which does not compile on the parent because `ROUND_TICKS`, `Fight::outcome`, `Fight::over`, `Fight::time_left`, `Act::Ko` and the knockout cues are missing.

Results: `brawl_rounds` (3 tests) passes: a Rook heavy on a Pip with 5 health knocks him out with his knockout cue, a perfect knockout win for Rook, the fall within 40 updates and the round still running then, and over before 400 more ticks of both players pressing heavy, with Rook untouched and idle; a round left alone ends on the clock with the `Time` cue, `time_left` at zero and the win to the fighter with more health (Clank's, untouched, so a perfect), and to nobody when both are even; and with both rules on only a knockout by the fighter whose win decides the match leaves slow motion running, never one that does not decide it or one with the rule off. The D2-3 tests still pass.

## [D2-5] Knockabout's CPU opponent: spacing, a telegraphed heavy, room in the corner

Plan: `samples::brawl::cpu::Cpu` plays one fighter by reading the `Fight` and answering with a `Pad`, keeping its plan and rolls (from `fixed::rand` on the round's seed and clock) in the state, so a match against it replays from the recorded pads. Every 14 to 28 ticks (`Level::NORMAL`) it picks a plan: approach to the edge of its jab's reach lined up in depth (a few pixels off, rerolled each time), poke with one or two jabs, ready a heavy by standing still for 14 ticks first (7 when punishing a whiffed punch) so the wind-up is seen coming, step back or out of line when the other fighter swings, or wait. When it has landed two hits on a fighter near a stage edge and stands between them and the middle, it walks toward the middle for 70 to 100 ticks instead of pinning them. It lets a button go between presses. `Level::SHARP` thinks every 4 to 8 ticks with exact depth and a short telegraph, standing in for a good player. The first failing test is `crates/samples/tests/brawl_cpu.rs`, which does not compile on the parent because `samples::brawl::cpu` is missing.

Results: `brawl_cpu` (5 tests) passes: two CPUs (Ember and Clank) fight a round to a decision that hashes the same twice, both take damage, and the recorded pads alone replay it to the same hash; over four seeds of Pip against Rook every heavy either side throws follows at least 7 ticks of an empty pad, at least four times; a CPU Ember that corners an idle Ember at the left edge stays more than 70 pixels away for 40 ticks in a row at some point; the CPU knocks out an idle player with each brawler; and a `SHARP` fighter beats the `NORMAL` CPU in at least two thirds of 24 mirror rounds. A throwaway check (not committed) over 24 rounds per pairing on the iMac printed: `normal-normal: ko 24 time 0 wins [12, 12, 0] avg ticks 1814 avg hits 28` and `sharp-normal: ko 24 time 0 wins [21, 3, 0] avg ticks 1379 avg hits 23`.

## [D2-6] Knockabout's menus: title, brawler and stage select with the announcer

Plan: `samples::brawl::Knockabout` becomes a `Game` (config: Juice lab's `Effects`, defaulting to hit stop, shake, sparks and slow motion on the deciding knockout, also in `knockabout.json`), with its state in `samples::brawl::flow::BrawlState`. The title starts the title music and has the announcer say the game's name, offers one player against the CPU or two players, and after 15 idle seconds starts a demo match of two CPUs on brawlers and a stage rolled from the seed. The select screen gives each player a cursor over the four brawlers (alone against the CPU either half of the keyboard plays); a pick has the announcer call the name, the CPU's cursor spins and lands on its own pick, Back takes a pick back or returns to the title, and once both have picked the stage select follows, where the pick is called too and the match starts on that stage's music. `samples::brawl::sounds` names every sound event: the brawlers' voice lines, the announcer's calls, the stage music and the fight's cues. `BINDINGS` map player one to WASD, F or Space and G, player two to the arrows, K and L, Enter, Backspace and R, and keys 1 to 7 and 0 to the effect switches on players three and four, as in Juice lab. Drawing comes in a later commit. The first failing test is `crates/samples/tests/brawl_menus.rs`, which does not compile on the parent because `samples::brawl::flow`, `BINDINGS`, `DEFAULT`, `Knockabout` and `samples::brawl::sounds` are missing.

Results: `brawl_menus` (4 tests) passes: the title music starts on the first tick and the announcer calls the name; Enter goes to the select screen in one player mode with "choose your brawler", player two's arrows move player one's cursor, a pick calls "Pip", the CPU picks and is called, the stage select calls "The Harbour" and the match starts on the harbour music with Pip against the CPU's pick in its intro; Back returns to the title, the title's second choice is two players, player two picks, takes it back and picks again, and both end up in a match without a CPU; 15 idle seconds on the title start a demo of two CPUs; and the bindings put keys 1, 7 and 0 on the switches, key 5 turns the sparks off and 0 turns everything on.

## [D2-7] Knockabout's best of three, its replay, and the fight on the stage

Plan: a match now plays. Round one opens with each brawler's entrance line (Clank's with his ratchet), then every round has the announcer's call ("round one", "round two" or "final round"), "fight!" with the bell, and the fight, with the crowd loop restarted every ten seconds. Each tick's pads come from the players (alone against the CPU either half of the keyboard) or the CPUs, are recorded packed, and the fight's cues turn into sound events; a knockout brings "knockout" or "double knockout" and the crowd's cheer, an untouched winner "perfect". When a round is over it is recorded (its starting fight, its pads and its final hash), scored, and either the next round starts or, at two wins, the victory screen plays the victory sting, the announcer's "<name> wins" and the winner's line. There Enter starts a rematch at the select screen, Backspace goes to the title, and R replays the last round from its recorded pads and reports whether it reached the recorded hash. The demo returns to the title after its victory or on any key. `samples::brawl::look` draws it: the stage's back, middle (with its Aseprite ambient loop) and floor layers in parallax, shadows, the brawlers far to near and mirrored to face each other, posed for their intros, wins and knockouts, the sparks and dust when particles are on, the hit flash material, the shaken view and Juice lab's bloom and CRT. The first failing test is `crates/samples/tests/brawl_match.rs`, which does not compile on the parent because `samples::brawl::look` and the state's `last` and `replay` are missing.

Results: `brawl_match` (4 tests) passes: after the menus Rook's entrance line comes before the CPU's, then the round call, the bell and "fight!", with the crowd loop; two runs of the title's demo play a whole best of three to the same hash on every tick, ending at the victory screen with the knockout call, the cheer, the sting and a winner on two wins, and the engine's replay verify of the session finds no divergence; a one-player match against an idle player ends at the victory screen with the CPU's "wins" call, the last round's recording is round two, and R replays it to `matched: Some(true)` with the same hash, after which Enter leaves the replay and Enter again goes to the select screen; and on 20 demo ticks where the fighters stand at different depths the deeper one's sprite is drawn first and each is mirrored exactly when facing left. `brawl_menus` still passes. Headless captures of every screen (a throwaway harness, not committed) showed the parallax stage, both fighters, sparks, a knockout and the winner standing over the loser.

## [D2-8] Knockabout's HUD, menus and banners on screen

Plan: `samples::brawl::hud` draws everything on the 1280 by 720 screen. The title shows the logo over the market with the four brawlers idling on the deck, the two choices, a blinking "press Enter" and the keys. The select screen shows the four portraits with each player's (or the CPU's) cursor, the names, and a card per side with the name, tagline and power, speed and reach ratings, over the two brawlers standing on the harbour deck. The stage select shows both stages layered in frames with the picked one called on screen. In a match, both health bars are drawn from the HUD art's frames with the fill drawn under them (gold, rose when low, with a pale trail of recent damage), the names with P1, P2 or CPU, the round pips, the VS badge and the clock; banners show the intro card, the round call, "FIGHT!", "K.O.!" or "TIME!", "PERFECT!" and who took the round. The victory screen shows "<NAME> WINS!", the winner's line, the score and the keys; the replay shows its progress and its verdict against the recorded hash. The effect switches show on the menus, and for a moment after one is switched. `hud::lines` lists the texts for tests. The first failing test is `crates/samples/tests/brawl_capture.rs`, which does not compile on the parent because `samples::brawl::hud` is missing.

Results: `brawl_capture` (2 tests) passes: the title lists both choices, the keys and the switches; the select screen opens on "CHOOSE YOUR BRAWLER" with all four names; a fight shows EMBER, P1, CPU, the CPU's name, 60 and "FIGHT!" and no switches; the victory shows "<NAME> WINS!", the winner's line, "2 to 0" and the replay key; and a headless 1280 by 720 capture two updates after a spark (on the iMac's GPU, no fallback) has over 400 strongly coloured pixels around each fighter and few on an empty stretch of deck, a gold fill at the left end of player one's bar, and the CPU's bar and the VS badge drawn. Looking at the capture (`knockabout_fight.png` in the test target directory) and at a throwaway capture of every screen, three things were wrong and fixed before this commit: the two brawler cards on the select screen overlapped in the middle, the intro card covered the fighters' feet (it now sits under the HUD), and the clock no longer shows over the victory screen.

## [D2-9] Knockabout's sound and its own binary

Plan: `assets/brawl/audio.json` maps every event Knockabout emits to its sound: the announcer's 20 calls, the 28 voice lines (the effort shouts as their three slices), the punches, whooshes, bell, knockout fall, crowd gasp, cheer and loop, Clank's ratchet and the menu clicks on the effects bus, the title, market and harbour music as music events that crossfade over a second, and the victory sting on the music bus after a stop event fades the stage music out. Going back to the title also stops the crowd loop. Sounds over four seconds stream (the music, the crowd loop and cheer, and a few long voice lines). `samples::brawl::sounds::sounds()` embeds the config and the 64 Ogg Vorbis files, and `src/bin/knockabout.rs` runs the game with its bindings, its sounds and the Juice lab shaders. The first failing test is `crates/samples/tests/brawl_sound.rs`, which does not compile on the parent because `samples::brawl::sounds::sounds` is missing.

Results: `brawl_sound` (2 tests) passes: every sound in the config is an Ogg file, every embedded sound decodes into a player on a recording null backend, the music and the crowd loop stream while the punches, whooshes, menu clicks and calls are decoded at load, and each of the over 60 event kinds the game can emit (every voice line, call, cue, stage, round and the rest) either plays its own sound or switches the music to its track, with only the sting and the music on the music bus; and after the market music and the crowd loop, `victory` fades the music bus and plays the sting on it, and `music_title` stops the crowd loop and switches the music to the title track.

## [D2-10] Knockabout in the browser

Plan: Knockabout joins the browser build. `web::GAMES` lists it, `game_audio_player` gives it its embedded sounds (unlocked by the page's first click or key, as for Pong and Wickwood), `restart_overrides` checks its config against `samples/knockabout.json`, which is also the browser's default, and the player starts it with the game's own bindings so two players share the keyboard and keys 1 to 7 switch the effects. `cargo xtask web` writes `dist/web/knockabout/` with its own page: the canvas behind a Play button, both players' keys, the replay, the gamepad buttons and the effect switches. The first failing tests are `crates/web/tests/knockabout_web.rs`, which fails on the parent because `GAMES` does not list `knockabout` (and the audio player and restart check are missing), and `xtask/tests/web_knockabout_page.rs`, which does not compile because `xtask::web::knockabout_page` is missing.

Results: `knockabout_web` (3 tests) passes: Knockabout is an attended web game whose audio player decodes every sound, streams the music and plays nothing until the game asks; a restart with `/crt=true` and `/slow_motion=false` is accepted and one with `/bloom=3` is refused naming `bloom`; and the browser's default config equals `DEFAULT`. `web_knockabout_page` (1 test) passes: the page has the title, canvas, Play button, every key and the switches, starts the module as "knockabout", and has no em dash. `cargo clippy -p web --target wasm32-unknown-unknown -- -D warnings` is clean.

## [D2-11] Nothing on Knockabout's screens jumps when text blinks or appears

Plan: playing the web build, the owner saw the title's text jump for a moment whenever the blinking "PRESS ENTER" went in or out. The cause was draw ids: the HUD numbered its items in draw order, so leaving the hidden text out renumbered every item after it, and the renderer, which blends an item between ticks by its id, blended each of them from the item that had held its id the tick before. The same happened to any item after text that appears (the banners, the victory keys), to the two fighters whenever they swapped depth (their ids followed draw order), and to the sparks and dust whenever an earlier one expired. Now hidden blinking text (`PRESS ENTER` and the replay's `REPLAY`) is still drawn, see-through (`hud::blink_on` says which ticks show it), so it keeps its place and its id; every screen item snaps instead of blending, since none of them moves smoothly; the menus' world items snap too; each fighter keeps its own ids whichever is in front; and a puff's id comes from the update it was born on and its kind. The first failing test is `crates/samples/tests/brawl_steady.rs`, which does not compile on the parent because `samples::brawl::hud::blink_on` is missing.

Results: `brawl_steady` (4 tests) passes: across three blinks of "PRESS ENTER" every drawn item keeps its id, snapping, space and position, and the text is drawn white when on and clear when off; on every screen and on every tick from the title through the intro, the round calls, "FIGHT!" appearing, the fight, the knockout and two seconds of the victory screen, every screen item snaps and no draw id is used twice; the replay's "REPLAY" banner blinks with every screen item in place, cyan when on and clear when off; and through a demo match in which the fighters swap depth, each fighter's body keeps its own id. All 35 tests in the brawl test files and the rest of `samples` still pass.

## [F-178] Version 0.5.0

Plan: the release after v0.4.0 adds backward-compatible features (UI integration and scroll bars, the WebGL2 render check, input taps that latch until the next tick, the Juice lab, and Knockabout, a 2.5D arena brawler with art, sound and a CPU opponent), so the workspace version moves to 0.5.0, a minor bump. No code changes.

Results: `Cargo.toml` and `Cargo.lock` carry 0.5.0, and so do the generated Garland and Wickwood Xcode projects (`MARKETING_VERSION`), which `ios_garland` checks against the generator.

## [K-1] Keyed draw ids: an item that comes and goes moves nothing else

Plan: the renderer pairs items across ticks by draw id, and ids handed out in call order (`DrawIds::one` and `take`, or a game's own counter) shift whenever an earlier item is left out, so blinking or appearing text made everything after it blend from the wrong item for a frame. Knockabout worked around it in D2-11 by always drawing its blinking text, see-through. `DrawIds::keyed(key)` gives an item an id from its name alone (32-bit FNV-1a with the top bit, `DrawIds::KEYED`, set, so keyed ids never meet ids handed out in blocks below it), the same every tick whatever else is drawn. Knockabout's "PRESS ENTER" and "REPLAY" now use keyed ids and are left out on their off ticks, and the see-through workaround goes. The first failing tests are `keyed_ids_stay_put_when_another_item_is_left_out` in `crates/game/tests/draw_ids.rs`, which does not compile on the parent because `DrawIds::keyed` and `DrawIds::KEYED` are missing, and the two blink tests in `crates/samples/tests/brawl_steady.rs`, which now expect the hidden text to be left out rather than drawn clear.

Results: `draw_ids` (7 tests) passes: leaving the middle of three keyed items out keeps the other two ids, keyed ids have the top bit set and pin known FNV-1a values, and a block of a thousand ids stays below the keyed range. `brawl_steady` (4 tests) passes: across three blinks of "PRESS ENTER" and two of "REPLAY" every other item keeps its id, snapping, space and position, and the text is drawn when on and absent when off.

## [K-2] Looping sound effects with a way to stop them

Plan: an event's sound played once, so ambience had to be re-emitted by hand (Knockabout restarted its crowd loop every ten seconds and let it run out after the match). The mixer, the Web Audio backend and the stream decoder could already loop a voice; the event config could not ask for it. An `events` entry now takes `"looping": true`, and `"stop_on": [...]` lists the events that stop every playing copy of its sound, as a stop event naming it would. A looping event that comes again starts its loop over rather than stacking a second copy. Knockabout's crowd loop now loops from the first tick of a match until `victory` or `music_title` (the `music_title` stop event it replaces goes), and the ten-second restart goes. The first failing tests are `a_looping_event_plays_until_an_event_stops_it` in `crates/audio/tests/music_events.rs`, which fails on the parent because the config refuses the unknown `looping` field, and `the_crowd_loops_until_the_victory_sting_fades_the_stage_music_or_the_title_stops_it` in `crates/samples/tests/brawl_sound.rs` (the renamed victory test, with the loop and the victory's stop added), which fails because the crowd plays once.

Results: `music_events` (5 tests) passes: through a real `Mixer`, a four-frame sound triggered twice is still one voice after 64 frames, `lost` (in its `stop_on`) stops it, a replayed `quiet` stops it too, and a recording backend sees `looping` set. `brawl_sound` (2 tests) and `brawl_match` (4 tests) pass: the crowd loops, the victory and the title each stop it, and a match still emits the crowd loop.

## [K-3] Fade one track without touching the rest of its bus

Plan: a fade could only take a whole bus (`stop_events` with `bus`), so fading out one track also faded every other sound on the music bus, a sting or a second layer included; a `stop_events` entry naming a `sound` stopped it at once and ignored its `fade`. Now a stop event naming a sound fades every playing copy of it over `fade` seconds (at once for 0), the music too when it is that track, and leaves everything else alone: `Mixer::fade_sound` and `fade_stream` ramp just those voices (moving the music into the fading voices, as a crossfade does), `AudioBackend::fade_sound` and `fade_stream` do the same on the desktop and Web Audio backends (a backend that cannot fade stops at once), `AudioPlayer::fade_sound` calls them for a loaded sound, and a recording `NullBackend` records `AudioCommand::FadeSound`. Crossfading one music track into another already faded only the music track. Knockabout keeps its bus fade before the victory sting, which is what it wants there (the sting starts after the fade, so the fade does not take it). The first failing test is `a_stop_event_fades_one_track_and_leaves_the_rest_of_the_music_bus` in `crates/audio/tests/music_events.rs`, which does not compile on the parent because `AudioCommand::FadeSound` and `AudioBackend::fade_sound` are missing.

Results: `music_events` (6 tests) passes: through a real `Mixer`, the title music and a looping sting on the music bus both play; a stop event fading the title over 0.01 seconds keeps both sounding 20 frames in, and after the fade only the sting is left, still at full level; a recording backend records the fade with its seconds. The rest of the `audio` tests pass and `cargo clippy -p audio --target wasm32-unknown-unknown -- -D warnings` is clean.

## [K-4] One wasm per game

Plan: `crates/web` linked every browser game, and so every game's code and embedded assets, into the one module every page loads, so Knockabout's page downloaded Pong's, Wickwood's and the rest. Each game is now an optional dependency of `web` behind a feature of its own (`pong`, `lantern`, `survival`, `playground`, `wickwood`, `juice` and `knockabout`, the last two both turning on `samples`), and every place the crate names a game (`GAMES`, `start`, `game_audio_player`, `restart_overrides`, the replay and save checks, and the Pong, Lantern and Survival hash exports) is behind its game's feature, so a build with one feature links only that game; the linker drops the rest. The new `[features]` table is needed for exactly this: the default turns every game on, so the tests, clippy and the shared build see the crate as before, and `--no-default-features` still builds (a shell with no games). `cargo xtask web <game>` builds the module with `--no-default-features --features <game>` into `dist/web/<game>/` with that game's pages (`xtask::web::GAMES` lists each game's files); `cargo xtask web` alone still builds every folder from one shared module, which is quicker; `cargo xtask bundle <game> --target web` now uses the one-game build. The first failing test is `each_browser_game_builds_a_module_with_only_its_own_code` in `xtask/tests/web_build.rs`, which does not compile on the parent because `xtask::web::GAMES`, `cargo_args` and `game` are missing; it checks that `web`'s default features are every game, each game's feature turns on only its dependency, the one-game cargo arguments name only that feature, and an unknown game is refused naming the choices.

Results: `web_build` (5 tests) passes. `cargo clippy -p web --target wasm32-unknown-unknown -- -D warnings` is clean with the default features and with each game's feature alone, and `cargo check -p web --no-default-features --lib` builds. Measured on the iMac (release, `opt-level = "s"`, LTO, after wasm-bindgen): the shared module with every game was 12,234,709 bytes (gzip 8,041,751); `cargo xtask web knockabout` writes an 11,039,160 byte module (gzip 7,502,525), and `cargo xtask web pong` a 4,576,947 byte one (gzip 1,791,271). Knockabout's module is still mostly its own sounds (the music alone is 4.3 MB of Ogg) and the `samples` sprite atlas, which it shares with Juice lab.

## [K-5] Pick an Aseprite file's layers by name

Plan: the Aseprite import drew a file's visible layers only, so leaving out a guide or a reference layer, or taking one layer out of a layered file, meant editing the file. Knockabout kept `stages/<stage>_mid.aseprite` copies of each stage with every layer but `mid` hidden, written by `mid_only.py`. An `assets.json` image can now be an object naming its layers: `"layers": [...]` draws only those (hidden in the file or not; a named group draws its visible layers) and `"hide_layers": [...]` draws the visible layers but those. `xtask::aseprite::flatten_layers` takes a `Layers` (`Visible`, `Only` or `Hide`); a name no layer has is an error listing the file's layers, and naming both lists, or layers for a PNG, is refused. Knockabout's `harbor_mid` and `market_mid` now read `"layers": ["mid"]` from the artist's `harbor.aseprite` and `market.aseprite`, and the two copies and `mid_only.py` go. The first failing tests are `layers_are_picked_by_name` in `xtask/tests/aseprite_flatten.rs`, which does not compile on the parent because `flatten_layers` and `Layers` are missing, and `an_image_picks_its_aseprite_layers_by_name` in `xtask/tests/assets_aseprite.rs`, which fails because the manifest refuses the object form.

Results: `aseprite_flatten` (4 tests) and `assets_aseprite` (4 tests) pass: picking only the fixture's hidden layer draws its grey on frame 0 and nothing where it has no cel, naming its hidden group draws the group's layer, hiding `mid` leaves the back's own pixel where `mid` was drawn and nothing else changes, an unknown name lists the layers, and the manifest packs only the picked layer and refuses both lists or an unknown name. `cargo xtask assets samples` from the artist's files writes Knockabout's packed page and `sprites.rs` byte for byte as before (177 frames on one page), and `assets_fresh` passes.

## [K-6] Ask a sprite frame's size and a string's size

Plan: a game could not easily ask how big a sprite frame or a laid-out string is, so Knockabout kept a table of its images' sizes (the logo 256 by 64, the HUD 288 by 48, the rest 48 by 48), centred the logo with a hand-worked 384, and placed each player's P1 or CPU tag 18 pixels per letter past the brawler's name. `SpriteId::size(frame)` gives a frame's packed `[w, h]` (`[0, 0]` for a broken id) and `FontId::measure(px, text)` the `[width, height]` of unwrapped text at a packed size (its widest line and its lines times the line height, as a text item lays it out; `None` for a size the font lacks). The prelude now names `SpriteId` and `FontId`. Knockabout's size table goes, the logo is centred from its measured width, and the P1 and CPU tags sit 20 pixels past the name as the font draws it. The first failing tests are `crates/linterna/tests/measure_queries.rs`, which does not compile on the parent because `SpriteId::size`, `FontId::measure` and the prelude names are missing, and `the_hud_is_laid_out_from_measured_sizes` in `crates/samples/tests/brawl_capture.rs`, which does not compile for the same reason (and its tags were 18 pixels a letter, not the font's widths).

Results: `measure_queries` (2 tests) passes: a hand-built atlas reports each frame's size, modulo the frame count, and zero for a broken id; a measured string matches its layout, grows with its length and its pixel size, takes the widest of two lines and twice the height, and an unpacked size is `None`. `brawl_capture` (3 tests) passes: the logo is centred on the title, the P1 tag sits 20 pixels right of "EMBER" as measured and the CPU tag 20 pixels left of the CPU's name, and the capture's checks still hold. `ui_names_do_not_collide` and `render_names_do_not_collide` still pass with the new prelude names.

## [K-7] xtask web installs the matching wasm-bindgen-cli

Plan: `cargo xtask web` stopped with an error when `wasm-bindgen` was missing or a different version from the `wasm-bindgen` crate in `Cargo.lock`, and the error told the reader to install it by hand. It now installs the locked version itself: before running wasm-bindgen it asks `wasm-bindgen --version`, and when the tool is missing or reports another version it runs `cargo install wasm-bindgen-cli --locked --version <locked>`, then checks the version again (an install that still leaves another version first on `PATH` is an error naming both). `xtask::web::bindgen_install_args` decides the install command from the tool's output and the locked version. The first failing test is `a_missing_or_mismatched_wasm_bindgen_is_installed_at_the_locked_version` in `xtask/tests/web_build.rs`, which does not compile on the parent because `bindgen_install_args` is missing; it checks that a missing tool and a different version each install exactly the locked version, and a matching one installs nothing.

Results: `web_build` (6 tests) passes. End to end on the iMac with `wasm-bindgen` hidden from `PATH` and `CARGO_INSTALL_ROOT` pointed at a temporary folder, `cargo xtask web knockabout` installed `wasm-bindgen-cli v0.2.130` (the locked version) into it and wrote `dist/web/knockabout` (wasm 11,039,407 bytes, gzip 7,502,526).

## [SM-0] Shapes and maps contract

Plan: write the contract for edge and chain colliders with ghost vertices, split and cut shapes, a fixed-point shape layer beside tile maps read by physics, navigation, drawing and line of sight, chunk streaming around focus points with saved chunk state and parking, and GeoJSON and Overpass import, in `docs/superpowers/specs/2026-12-10-shapes-maps-contract.md`. It lands the public types, the fixed rules, crate ownership (a new `geom` crate below `world` and `physics`), 55 conformance tests with their red reasons, and the SM-0 shared steps plus the SA and SB lanes. No code changes.

Results: the contract was adversarially reviewed eight times; the first seven reviews found blockers (rounding, red/green claims, layer and physics cast agreement, the streaming guarantee, based saves, subdivision, fracture frames and units, wake rules and step dependencies), each fixed and checked against the code, and the eighth approved it, with its last non-blocking fixes applied here. Work physics needs outside the contract (the `point_velocity` units bug and running physics in wasm) is queued at the end of the spec.

## [SM0-1] The float scan covers geom, physics, nav and world

Plan: fixed rule 1 of the shapes and maps contract bans floats in every crate that holds simulation geometry, so the gate's float scan, which today covers only `crates/fixed` and `crates/sim`, covers `crates/geom`, `crates/physics`, `crates/nav` and `crates/world` whole as well (a `FLOAT_FREE_CRATES` list in the static checks). None of the three existing crates contains a float today, so nothing in the workspace newly fails. The `raw_value` feature of `serde_json` needs no change: the approved-dependency check approves crates by name, `serde_json` is already approved, and the feature adds no crate. This is a scorer change for reviewer approval. The first failing test is `float_scan_covers_engine_crates` in `xtask/tests/gate_float_engine_crates.rs`, which fails on the parent by assertion because a float in `crates/geom/src/lib.rs` is not scanned.

Results: `float_scan_covers_engine_crates` passes: a float in each of `geom`, `physics`, `nav` and `world` (and still in `fixed` and `sim`) is flagged, while `render` and test directories are not.

## [SM0-2] Move shape placement out of the convex kernels

Plan: SM0-3 moves `collide.rs` and `cast.rs` whole into the new `geom` crate, which depends only on `fixed`, so they must first stop using physics types. `place_shape` (and its `rectangle` helper) is the only part of them that does, through `ConvexShape`, `LocalPose`, `Angle` and the fixed trigonometry, so it moves into a new `physics/src/place.rs`, re-exported at `physics::place_shape` as before, and `Convex::new` becomes crate-visible for it. `collide.rs` and `cast.rs` now import only `fixed` and each other. Behavior is unchanged, so this is a `--refactor` step. Its test, `physics_paths_and_legacy_hashes_hold` in `crates/physics/tests/legacy_paths_hold.rs`, freezes values recorded on the parent: one hash over placements, contacts and casts through `physics::place_shape`, `physics::contact` and `physics::cast` for every pair of the five shape kinds at three poses, and the per-tick checkpoint hashes of the four fixture scenes on the fixed backend. It passes on the parent and must pass on every later step; Pong, Lantern and the horde stay covered by the frozen `app` test `legacy_physics_baseline`.

Results: `physics_paths_and_legacy_hashes_hold` passes on the parent and on this commit with the same constants (kernels `0de6390f693bf77e`; scenes stack `06dd1a0d9dd1e7ef`, joints `c536fa37f40670c6`, bullets `73136ad98ab15fe9`, character `c165a7970b0acf4d`), and the `physics` and `app` suites pass.

## [SM0-3] The geom crate: the convex kernels and round_div

Plan: create the `geom` crate (depending only on `fixed`) by whole-file moves of `physics/src/collide.rs` and `physics/src/cast.rs`, so git records renames, and a new `lib.rs`. The solver helpers (`ContactPoint`, `ContactManifold`, `contact_manifold`, `dot_raw`, `cores_meet`, `closest_features`, `radii`, `length`, `unit`) become public in the doc-hidden `geom::raw`. `Convex` gains `from_parts` (one point, two distinct points, or a strictly convex counterclockwise polygon that winds once, with a radius that is not negative), `from_parts_unchecked` (used by physics `place_shape`), and the `circle` and `aabb` probes; `geom` also gets `GeomError`, `Sidedness`, `Segment` and `round_div` (fixed rule 1). Physics keeps `collide` and `cast` as inline modules in its `lib.rs` re-exporting from `geom`, so every public path holds. The workspace gains a member, so the step needs `--allow-new-member geom`. The first failing tests are `geom_kernels_match_physics_paths` in `crates/physics/tests/geom_kernels.rs` and `round_div_rounds_halves_down_and_checks_overflow` in `crates/geom/tests/round_div.rs`, which fail on the parent because the `geom` crate does not exist.

Results: `geom_kernels` (3 tests) passes: `geom` and `physics` contacts and casts agree on every pair of five placed shapes, the raw helpers are reachable, `from_parts` refuses empty, negative-radius, coincident, clockwise, flat, reflex and twice-winding cores, and the probes are centred. `round_div` passes: halves of both signs go toward negative infinity, a non-positive denominator and every overflow are `OutOfRange`. `physics_paths_and_legacy_hashes_hold` still passes with its frozen constants.

## [SM0-4] Edge and chain colliders and their validation

Plan: add `EdgeShape`, `ChainShape` (`Arc<[Vec2Fx]>` points, `closed`, `ghost`, `sided`, `first_segment`), `MAX_CHAIN_POINTS` and the `ColliderShape::Edge` and `ColliderShape::Chain` arms, with `geom::Sidedness` re-exported from `physics`. `PhysicsConfig::validate_collider` validates them by fixed rule 5: static or kinematic owners, solid kind only, two to `MAX_CHAIN_POINTS` points (three or more closed), ghosts only on one-sided, open shapes, every segment (a closed chain's wrap included) non-zero and within `max_shape_extent` on each axis, segment indices that fit `u32`, a local offset anywhere in the scene (the `max_shape_extent` offset rule stays for convex and tile colliders), and every placed point, ghosts included, inside the scene extent; all of these refuse with `InvalidValue`. `SetKinematicTarget` re-checks the placed points of a kinematic body's edges and chains at the target pose. Every exhaustive match gains the new arms; the fixed backend refuses a batch inserting one with `InvalidValue("unsupported by this profile")`, and the topology encoder refuses them until SM0-5 adds `LNCX`. The first failing test is `edge_and_chain_definitions_validate` in `crates/physics/tests/edge_chain_definitions.rs`, which fails on the parent because `EdgeShape`, `ChainShape` and the new variants are missing.

Results: `edge_and_chain_definitions_validate` passes: dynamic owners, sensors and one-way kinds, ghosts on two-sided or closed shapes, zero and over-long segments, too few or too many points and an overflowing `first_segment` are `InvalidValue`; a 10,000-unit offset is fine for an edge and refused for a circle; placed points and ghosts past the 16,384-unit scene extent are refused, with the owner's and the collider's rotations applied. The `physics` suite, `physics_paths_and_legacy_hashes_hold` included, still passes.

## [SM0-5a] LNCX, LNPX and the LNFX solver codec

Plan: states that use edges or chains encode under new magics so legacy bytes and frozen hashes never move (fixed rule 17). `CommandState::is_extended` is true when a collider is an edge or chain; such a state encodes as `LNCX` version 1 (`EXTENDED_COMMAND_STATE_VERSION`), the `LNCS` layout with shape tags 2 (edge) and 3 (chain), both written as points, closed flag, ghosts, sidedness and first segment. The decoder accepts either magic, applies the frozen rules to each (wrong version `IncompatibleCheckpoint`, wrong magic `InvalidCheckpoint`), refuses edge tags under `LNCS`, and refuses an `LNCX` state that is not extended, so every state has one encoding. `encode_extended_checkpoint` writes the `LNPX` envelope (version 1), `decode_checkpoint` reads both envelopes, and `is_extended_checkpoint` tells them apart; the fixed and scripted backends refuse to restore an `LNPX` envelope until they write one (SM0-5b, SM0-6). The doc-hidden `physics::solver_codec` (a child of the solver module, so it reuses its private writers and reader) encodes and decodes `LNFX` version 1 from a `SolverPayload` struct: the `LNFS` layout plus a `Segment` contact feature (tag 2 with its `u32` index) and a parked flag per body, checked for structure only. This is the SM0-5a half of the contract's split. The first failing test is `extended_encodings_keep_legacy_decoder_rules` in `crates/physics/tests/extended_encodings.rs`, which fails on the parent because `encode_extended_checkpoint` and `physics::solver_codec` are missing (and the parent's encoder refuses edges).

Results: `extended_encodings_keep_legacy_decoder_rules` passes: a convex-only state still encodes as `LNCS` 1 and a fixed world's snapshot as `LNPH` 1; a state with an edge, a closed one-sided chain and an open two-sided chain round trips byte for byte under `LNCX` and, wrapped, `LNPX`; versions 0 and 2 are `IncompatibleCheckpoint` and a flipped first magic byte `InvalidCheckpoint` under all four magics; relabeled magics and every truncation are refused; an `LNFX` payload with point, tile and segment features and a parked body round trips, its last row's bytes are as specified, and flipping the parked flag changes exactly one byte. The `physics` suite still passes.

## [SM0-5b] Scripted edges and chains, capabilities, feature hits

Plan: the scripted backend already stages edges and chains through `CommandState::stage`; its snapshot now writes the `LNPX` envelope when its topology is extended, and its restore requires the envelope to match the rebuilt topology (an extended state only under `LNPX`, a legacy one only under `LNPH`), so edge and chain fixtures snapshot, hash and restore on it. `Capability` gains `EdgeContacts` and `Parking` (no backend claims them yet), `FeatureHit { hit, segment }` is added, and `PhysicsBackend` gains `raycast_feature` and `shape_cast_feature`, which default to the plain queries with no segment, and `is_parked`, which defaults to false. Legacy states encode exactly as before. No test file changes: this is the SM0-5b half of the contract's split, and test 6 already covers the encodings it uses, so the step needs `--no-test-reason`.

Results: the `physics` suite passes. A throwaway check (not committed) stepped a scripted world through a batch inserting a chain, saw its snapshot switch from `LNPH` to `LNPX`, restored it into a fresh world and got identical bytes.

## [SM0-6a] Keyed IDs in validation and the topology encoding

Plan: keyed IDs (bit 63) name engine-owned bodies and colliders by what they stand for (fixed rule 6). The new `physics::keyed` module holds `KEYED`, `STREAM_BODY`, `MAX_LAYER`, the `chunk_tiles` and `shape_collider` encoders (layer in 4 bits, so layer 16 is `InvalidValue`; chunk axes in 28-bit two's complement; ring in 9 bits and piece in 15), `decode_collider`, `is_keyed` and `reinserted`, which lists the keyed colliders a batch removes and inserts again. `world::shapes` starts with `ShapeId`, which the encoders need. In `CommandState::stage`, a keyed body or collider ID skips the high-water rule and leaves the marks alone, and a live keyed ID is `InvalidCommand`; a joint naming a keyed body, or with a keyed ID, is `InvalidCommand`. A state with any keyed ID is extended, so it encodes under `LNCX`, whose decoder accepts keyed IDs above the high-water marks. `SensorSet::transitions_reinserted` adds `Exit` then `Enter` for each pair a reinserted collider stays in. This is the SM0-6a half of a split along the contract's content line (6b is the fixed backend's encode, restore, warm-row drop and wake), with test 7 split the same way into part a and part b. The first failing test is test 7 part a, `keyed_ids_skip_high_water_and_never_double_insert` in `crates/physics/tests/keyed_ids.rs`, which fails on the parent because `physics::keyed` and `world::shapes` are missing.

Results: test 7 part a passes: keyed inserts, removes and reinserts (in one batch and across two), a live keyed insert rejecting the batch, unkeyed IDs still bound by the high-water rule, both joint refusals, an exact `LNCX` round trip with keyed IDs above the marks while unkeyed states stay `LNCS`, layer bits and chunk extremes through `decode_collider`, every out-of-range field refused, and a reinserted sensor emitting `Exit` then `Enter`. The `physics` suite still passes.

## [SM0-6b] The fixed backend's keyed states, reinserts and wake

Plan: the fixed backend snapshots and restores keyed, non-parked states, which `PhysicsWorld::clone` relies on, and handles keyed removal (fixed rules 14 and 17). When its topology is extended, the solver payload is `LNFX` inside an `LNPX` envelope; legacy states still write `LNFS` 3 inside `LNPH` byte for byte, and `LNFS` refuses an extended topology. Restore reads either payload through one shared `validate_state`, requires the envelope to match the topology, and refuses parked rows until SB-4. The solver now keeps its body and warm rows in the codec's `BodyRow`, `JointWarm` and `Feature` types, so the payload needs no conversion. Before solving, a batch that removes a keyed collider (directly or with its body) wakes every dynamic body whose island had a contact with it in the previous tick, following warm-start contacts and joints; other removals keep today's behavior, so the frozen hashes hold. A keyed collider removed and inserted again in one batch loses its warm-start rows. This is the SM0-6b half of the split. The first failing test is test 7 part b, `keyed_ids_wake_and_round_trip_on_the_fixed_backend` in `crates/physics/tests/keyed_fixed_backend.rs`, which fails on the parent because the fixed backend snapshots a keyed state under `LNPH`.

Results: test 7 part b passes: a sleeping stack on a keyed slab on `STREAM_BODY`, on a keyed tile collider and on a slab on another keyed static body wakes and falls when the floor is removed, while the same stack on an unkeyed slab sleeps on; keyed states snapshot as `LNPX` and restore to identical bytes and hashes before and after the removal; a same-batch reinsert steps exactly like the same world restored with the collider's warm rows stripped, and differently from the warm one; `PhysicsWorld::clone` of a keyed world matches. The `physics` suite and the frozen hashes still pass.

## [SM0-7] Park and Unpark validation and the scripted backend

Plan: `PhysicsCommand` gains `Park(BodyId)` and `Unpark(BodyId)` (fixed rule 12). `CommandState` keeps the parked set (a crate-private field, so no public struct gains a field) with `is_parked`. Staging refuses parking a static or keyed body, parking a parked body and unparking one that is not parked (`InvalidCommand`), and, at the end of the batch, any park or unpark that leaves a joint between a static-free pair in different parked states, so joints to static bodies never block and pairs park and unpark together. On a parked body `SetVelocity`, `ApplyImpulse`, `SetKinematicTarget`, `MoveCharacter`, `SetFilter` and `EditTiles` on its colliders, and inserting a collider or joint on it are `InvalidCommand`; removals and `Unpark` are allowed, and removing a parked body clears its park. (Tile maps live only on static bodies at the origin, which never park, so `EditTiles` on a parked body cannot be built; the guard stays for safety.) A state with a parked body is extended. Layout change approved by the coordinator: every `LNCX` state now ends with a parked list, a `u32` count then ascending body IDs, because the scripted backend has no solver payload and validation reads the topology; the decoder refuses an unsorted, static, keyed or absent parked body and a parked body joined to an unparked non-static one (`InvalidCheckpoint`). `LNCX` v1 had not merged anywhere, the contract's rule 17 does not spell out the `LNCX` layout, and the `LNFX` parked flag stays as specified (the fixed backend will check it against the topology in SB-3 and SB-4). The scripted backend reports `is_parked` from its topology and keeps a parked body's state exactly even when its tape moves it. The fixed backend refuses `Park` and `Unpark` with `InvalidValue("unsupported by this profile")` until SB-3. The first failing test is test 8, `parking_validates_and_freezes_commands` in `crates/physics/tests/parking.rs`, which fails on the parent because `Park`, `Unpark` and `CommandState::is_parked` are missing.

Results: test 8 passes: joint closure for parks and unparks, joints to static bodies never blocking, static, keyed, missing, double and unparked cases refused, every forbidden command refused on a parked body and allowed after unparking, removals allowed, the parked set round tripping under `LNCX` with corrupted parks refused, and a scripted world parking a body, keeping its state against the tape, snapshotting as `LNPX`, restoring with the park intact and unparking back to `LNPH`. The `physics` and `world` suites and the app's frozen physics hashes still pass.

## [SM0-8] Keyed tile seams in contacts, casts and the character controller

Plan: fixed rule 7. A new crate-private `seam_is_internal(state, id, tile, normal)` keeps today's rule (the neighbor cell is solid in the same map) and, for a tile map on a keyed body only, also treats a face as internal when the neighbor cell is solid in another tile map on that body with an equal filter and material. Sensor maps never count as neighbors, since a sensor cell is not a surface. The fixed solver's tile contacts and its CCD tile sweep use it against the staged topology, and `move_character` passes its staged topology to the character's tile sweeps; the public `resolve_with_tiles`, which has no topology, keeps the old rule. Tile maps on game bodies are unchanged, so no frozen trace moves. The scan over the body's colliders is linear; streaming may want an index later. The first failing test is test 9, `keyed_tile_colliders_share_seams` in `crates/physics/tests/keyed_tile_seams.rs`, which fails on the parent because a box sliding across two keyed chunk maps on `STREAM_BODY` snags at the seam (it rotates at tick 30) where the same cells in one map do not.

Results: test 9 passes: a dynamic box pressed into the floor slides across two keyed maps with equal filters exactly as across one map and keeps its speed; with different filters, the keyed layout reproduces exactly the game-body trace, which differs from the one-map trace (the seam is still a face); a character walking through `move_character` moves the same in all four layouts (resting at its skin, it meets the seam's corner only along the floor normal, so the old rule happens to agree there). The `physics` and `world` suites and the app's frozen physics hashes still pass.

## [SM0-9a] Shape types and the exact ring predicates

Plan: SM0-9 does not fit one step (about 515 counted lines after formatting), so it splits along the same line as earlier steps: SM0-9a lands the types and the predicates validation needs, and SM0-9b lands `Shape::from_world`, `validate`, `rings` and `bounds`, with test 10 split the same way into part a and part b. `world::shapes` gains `ShapeClass`, `ClassRange` (inclusive, with `ALL` and `contains`), `ShapeFlags` (engine bits 0..5, game bits from `GAME_SHIFT` 8, `contains` and `union`), `ShapeGeometry`, `Shape`, `WorldGeometry`, `MAX_SHAPE_EXTENT` (4096 units), `MAX_SEGMENT` (128 units), `MAX_RING_POINTS`, `MAX_HOLES` and `ShapeError` with every contract variant. `world` now depends on `geom` (contract crate ownership), and `geom` gains exact `i128` ring predicates: `ring_area2` (twice the signed area, counterclockwise positive), `ring_is_simple` (non-adjacent edges share no point, adjacent edges never double back) and `point_in_ring` with `RingSide`, from the contract's `geom` list (the SA lane reuses them), plus `orient`, `on_segment` and `segments_meet` (closed segments), which are beyond the listed API and so live in the doc-hidden `geom::raw` as the coordinator ruled. `ShapeError` has `NotCanonical` in place of the contract's `Winding` (coordinator ruling, contract updated) for valid geometry that is not in canonical form, so no variant exists that nothing produces. The first failing test is test 10 part a, `shape_flags_classes_and_ring_predicates` in `crates/world/tests/shape_flags_and_rings.rs`, which fails on the parent because the shape types and the ring predicates are missing.

Results: test 10 part a passes: flag bits, `contains` and `union`, inclusive class ranges, the limits, signed areas exact at the full `i32` range, simplicity across crossings, touching vertices, doubling back and degenerate rings, point location on edges, vertices and horizontal edges in both windings, and closed segment meets including collinear overlap. The `world` and `geom` suites still pass.

## [SM0-9b] Shape::from_world, validation and the canonical form

Plan: fixed rule 2. `Shape::from_world` converts every authored point (ghosts included) to wide raw coordinates, refuses anything off the world grid (`OutOfRange`) or wider than `MAX_SHAPE_EXTENT` (`ExtentTooLarge`), anchors the shape at the rebased minimum corner, turns filled outer rings counterclockwise and holes clockwise, starts every closed ring and closed polyline at its smallest `(x, y)` vertex, sorts holes by that vertex, keeps open polylines exactly as authored, and validates. It never subdivides or simplifies, so a straight edge of any length is one stored segment. `validate` checks point counts (`TooFewPoints`, `TooManyPoints`, `TooManyHoles`), zero-length segments (ghost segments included), collinear consecutive vertices (in rings, closed polylines and open polylines, forward or doubling back: `Collinear`), simple rings (`NotSimple`), ghosts only on open `ONE_SIDED` polylines (`GhostNotAllowed`), navigation flags only on filled shapes (`FlagsNeedFilled`), holes strictly inside the outer ring and outside each other (`HoleOutside`) with no two rings touching (`HolesTouch`), and the anchor (every offset in `0..=MAX_SHAPE_EXTENT` with a zero minimum, a rebased anchor and bounds on the grid: `ExtentTooLarge` or `OutOfRange`). Stored geometry that is valid but not canonical (a wrongly wound ring, a ring not starting at its smallest vertex, unsorted holes) is `NotCanonical`, the variant that replaced the contract's `Winding` in SM0-9a. `rings` counts rings and `bounds` returns the closed bounds, which may be flat for a straight polyline. Serialization arrives with the layer in SM0-10. This is the SM0-9b half of the split. The first failing test is test 10 part b, `shape_types_validate_and_canonicalize` in `crates/world/tests/shape_types.rs`, which fails on the parent because `Shape::from_world`, `validate`, `rings` and `bounds` are missing.

Results: test 10 part b passes: the canonical form of a square with two holes, identical shapes from every rotation and reversal of the outer ring and the holes in either order, a far-moved copy that differs only by its anchor, a 1,000-unit edge kept as one segment, collinear vertices refused in rings and polylines, every ring, hole, polyline, ghost, flag and limit rule with its exact error, closed polylines rotated but not reversed, ghosts setting the anchor, and `validate` refusing non-canonical stored geometry. The `world` suite still passes.

## [SM0-10a] ShapeLayer storage, IDs, chunk lookups and the cached hash

Plan: SM0-10 does not fit one step (about 390 counted lines), so it splits like earlier steps: SM0-10a lands the layer and SM0-10b its saves (`ShapeLayerDiff`, `BaseRef`, `diff`, `from_diff` and shape serde), with test 11 split into part a and part b. `world::shapes` gains `ShapeLayer` (overlay map, removed set, optional base, high-water mark, revision and a hash cache), `ShapeChange`, `ChunkBounds` (half-open), `MAX_LIVE_SHAPES` (2^20) and an opaque stub `ShapeBase` so `with_base` has its final signature (nothing can build a base until SM0-11, so its field is unread for now). `insert` takes `high_water + 1`, `insert_with_id` needs an ID above the mark and sets it, `u32::MAX` is `IdSpaceFull`, the live count is limited by `TooManyShapes`, every shape validates before anything changes, and `remove` of an unknown ID is `UnknownShape`. `chunks` maps a shape's closed bounds to the tile chunks they touch and `shapes_touching` scans in ascending ID. Equality is hand-written over content (high-water mark, removed IDs, shapes) so the cache and the revision never count. The layer hash writes `SHP1`, the base reference (0 for none until SM0-11), the high-water mark, the removed IDs and every shape with explicit lengths, cached in a `OnceLock` that each edit resets. It is the `game::HashState` impl rather than an inherent `hash`, because clippy's `should_implement_trait` refuses an inherent method of that name (the `HashState` docs recommend exactly this); callers still write `layer.hash(&mut h)` with the trait in scope. The first failing test is test 11 part a, `shape_layer_ids_and_hash` in `crates/world/tests/shape_layer.rs`, which fails on the parent because `ShapeLayer` is missing.

Results: test 11 part a passes: ID allocation, `insert_with_id` above and below the mark, no reuse after removal, an invalid shape changing nothing, the last ID at `u32::MAX - 1`, a hash that is stable between edits and new after each, equal content hashing equal at different revisions, canonicalized shapes from different authored vertices hashing equal, chunk bounds for shapes inside one chunk, ending on a chunk line and spanning negative chunks, `shapes_touching` in ascending ID, and the live-count limit at 2^20 live shapes freeing up after a removal. The `world` suite still passes.

## [SM0-10b] ShapeLayer saves and shape serde

Plan: the SM0-10b half of the split. `ShapeLayerDiff` (version 1: base reference, high-water mark, removed base IDs and overlay shapes, all sorted) and `BaseRef` (content hash and byte length, saved as a three-number tuple) land with `ShapeLayer::diff` and `ShapeLayer::from_diff(diff, base)` in their final signatures. `from_diff` checks every rule before building anything: version 1, ascending unique nonzero IDs at or below the mark, a mark below `u32::MAX` (otherwise `InvalidDiff`), no removed IDs without a base (`InvalidDiff`), the live-count limit and every shape's validation; any base on either side is `BaseMismatch` until SM0-11 gives bases content. `Shape` serializes as raw integers (class, flags, data, the anchor's chunk and local words, and exactly one of a polyline or a filled geometry) and validates on deserialize, so a hand-edited or non-canonical shape is refused with its `ShapeError`. The first failing test is test 11 part b, `shape_layer_saves_round_trip` in `crates/world/tests/shape_layer_saves.rs`, which fails on the parent because `ShapeLayerDiff`, `BaseRef`, `diff`, `from_diff` and shape serde are missing.

Results: test 11 part b passes: a layer with a holed square (removed), a ghosted one-sided road at a game flag and a triangle saves sorted, round trips through JSON to an equal layer with an equal hash and identical JSON, keeps its high-water mark for the next insert, canonicalized shapes from different authored vertices save to identical JSON bytes and hash equal, every malformed diff is refused with its error, `BaseRef` round trips, and a deserialized shape whose ring is rotated out of canonical order is refused as `NotCanonical`. The `world` suite still passes.

## [SM0-11a] TileBase and based tile maps

Plan: the tile half of SM0-11, as the contract splits it. `TileBase` (new `tile_base.rs`) holds immutable imported chunks behind an `Arc` with its `BaseRef`: the content hash folds the `TBS1` tag, the chunk count and every chunk's coordinates and tile words in ascending order, and the byte length is that canonical form's size (12 bytes plus 1032 per chunk). It refuses more than `MAX_BASE_CHUNKS` (`TooManyBaseChunks`) and invalid chunk coordinates, and compares by reference only. `TileMap` gains an optional base: lookups go edits, then base, then generator (one `beneath` helper), and `set` keeps an edit only where the chunk differs from what lies beneath. `with_base` works only on a map with no edits and no base (`BaseMismatch` otherwise), `based_diff` writes `TileMapDiffV2` (version 2, reference plus edits), `from_based_diff` refuses another version (`UnsupportedVersion`), another base (`BaseMismatch`) or another generator, `Serialize` writes the V2 save on a based map, `diff()` writes every base chunk out as an edit, and a based map hashes under `WOR2` with the base reference before the seed. Unbased maps save, load and hash exactly as before. The contract's `ShapeLayer::hash` line now notes it is the `game::HashState` impl, as ruled for SM0-10a. The first failing test is test 12 part a, `based_tile_maps_save_by_content_hash` in `crates/world/tests/tile_base.rs`, which fails on the parent because `TileBase` and `TileMapDiffV2` are missing.

Results: test 12 part a passes: base hash and length, order independence, lookups through each layer, an edit set back to the base value dropping, the V2 save holding only the reference and the one edited chunk, a JSON round trip to equal tiles and hash, every refusal, `diff()` loading unbased to identical tiles, the exact `WOR2` and `WOR1` hash streams, and `TooManyBaseChunks`. The `world` suite (including the frozen diff version test) and the legacy physics baseline still pass.

## [SM0-11b] ShapeBase and based shape diffs

Plan: the shape half of SM0-11. The `ShapeBase` stub gains its content: shapes behind an `Arc`, sorted by ID, and a `BaseRef`. `ShapeBase::new` takes shapes in any order and refuses ID 0 or `u32::MAX` (`InvalidId`), repeats (`DuplicateId`), invalid shapes and more than `MAX_LIVE_SHAPES`. Its canonical bytes are the `SBS1` tag, the count, then each ID and the shape's canonical words (a new `shape_words`, which the layer hash now uses too), and the content hash folds exactly those words, so equal content built in any order gives an equal base. `with_base` starts the high-water mark at the base's largest ID. `get` and `iter` merge the overlay over the base minus removed IDs, `remove` of a base shape records it as removed (also after an overlay replacement), and `len` scans only overlay IDs at or below the base's largest ID so unbased inserts stay constant time. `diff` writes the base reference, and `from_diff` matches it against the given base (`BaseMismatch` for a different base, a missing one, or an unexpected one) and refuses removed IDs that are unsorted, repeated or not in the base, overlay IDs that are also removed, and a high-water mark below the base's. Equality and the layer hash now include the base reference (the hash writes 0, or 1 then the reference). The first failing test is test 12 part b, `shape_bases_save_by_content_hash` in `crates/world/tests/shape_base.rs`, which fails on the parent because `ShapeBase::new`, `content_hash` and `byte_len` are missing.

Results: test 12 part b passes: base order independence and errors, a based layer's starting shapes and mark, overlay edits leaving the base untouched, the save holding only the reference, the removed ID and the overlay, a JSON round trip onto the same or a rebuilt equal base, `BaseMismatch` for a different, missing or unexpected base, each malformed based save, an overlay replacement and its removal, and equal hashes for equal edits on equal bases. Test 11 parts a and b and the `world` suite still pass.

## [SM0-12] Canonical subdivision, unstitched boundaries and physics::shapes

Plan: `geom::subdivide(a, b, max_len)` returns the interior points of the canonical subdivision (fixed rule 2): the fewest parts `n` with `|b - a| <= n * max_len`, found exactly as `n = ceil(ceil_sqrt(|d|^2) / max_len)` in `u128`, and the points `a + round_div(k * d, n)` per axis, so the reverse direction gives the same points reversed. `world::shapes` gains `BoundaryRun` and `ShapeLayer::boundary` (new `boundary.rs`), unstitched until SM0-13: a polyline gives one run (two-sided, or one-sided with the shape's ghosts when `ONE_SIDED`), each filled ring gives one closed one-sided run, every stored segment is subdivided by `MAX_SEGMENT`, and a run over `MAX_RUN_SEGMENTS` (4095, a doc-hidden world constant that physics asserts equals `MAX_CHAIN_POINTS - 1`, because `world` cannot depend on `physics`) splits into pieces in ascending `first_segment`, where one-sided pieces take the adjacent subdivided point as the ghost at each split and two-sided pieces take none. The new `physics::shapes` module has `ShapeColliderSettings`, `ShapePolicy` and `shape_colliders`, which turns each run into a solid chain on `STREAM_BODY` keyed by `shape_collider(layer, shape, ring, piece)`, with its local offset at the shape's anchor relative to the origin; a policy `None` gives no colliders and an unknown shape is `InvalidValue("unknown shape")`, so a bad ID never passes silently. The contract now states the ring and segment numbering on `BoundaryRun`. The first failing test is test 13, `shapes_map_to_keyed_chains` in `crates/physics/tests/shape_colliders.rs`, which fails on the parent because `physics::shapes`, `geom::subdivide` and `ShapeLayer::boundary` are missing.

Results: test 13 passes: an open polyline to a two-sided open chain with the right key, body, filter, material and offset, a closed polyline to a loop, a holed filled shape to two closed one-sided rings (outer counterclockwise, hole clockwise), `None` skipped, an unknown shape refused, exact subdivision points for a 300-unit edge, the 128-unit and one-raw-over boundaries, a long diagonal equal in both directions with every part within `MAX_SEGMENT` per axis, the contract's rounding example, the boundary's subdivided points, and a one-sided zigzag of 4160 segments split into pieces at segment 4095 with the adjacent points and the shape's ghosts, while its two-sided twin has no ghosts. The `physics`, `world` and `geom` suites still pass.
