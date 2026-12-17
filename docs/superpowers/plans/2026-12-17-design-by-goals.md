# Design by goals (DG): plan

Implements `docs/superpowers/specs/2026-12-17-design-by-goals-contract.md` ("the contract"; "rule N" and "test N" below are its fixed rules and conformance tests). Every step follows `docs/PROCESS.md`: one branch `step/DG-<n>-<slug>` from the tip of `develop`, at most 300 changed lines of non-test source (600 for a game crate that depends on the facade), the failing test written first and seen to fail on the parent, a `## [DG-n] ...` LOG entry with the plan, the first failing test and the results, the gate on the step's commit, fast-forward on `GATE: PASS`.

## Shape

- **`goals`** (new, float-free) holds everything that decides a number: the file, the skill layer, the run loop, metrics, statistics, the local executor, the tuner, the report and its pictures. It has no knowledge of any particular game; `goals::conformance::Corridor` is its test game.
- **`goals_remote`** (new) holds the SSH executor and the worker protocol, apart from `goals` so the core never spawns processes.
- **`agent`** and **`app`** register bots, expose the command line and the agent tool, and composite heat maps over captures. **`pong`** and **`lantern`** gain the first real bots and goals files. **`linterna`** gains the `goals` feature.

## Milestones

| Milestone | Steps | What it proves |
| --- | --- | --- |
| M1 File and skill | DG-P, DG-1a, DG-1b, DG-G, DG-2a, DG-2b | The engine can run a game without recording and test a condition on one state; goals are stated in a validated file; a bot's intents are made human by a profile |
| M2 Runs and numbers | DG-3a, DG-3b, DG-4a, DG-4b, DG-5a, DG-5b | Runs are exact and reproducible on any number of cores; statistics are integer and honest about censoring |
| M3 Search | DG-6a, DG-6b | A deterministic tuner meets a goal on a game with a known answer, within a budget, confirmed on held-out runs |
| M4 Report | DG-7a, DG-7b, DG-8a, DG-8b | A report anyone can reproduce, with kept replays, heat maps and difficulty curves |
| M5 Integration | DG-15, DG-9a, DG-9b, DG-10a, DG-10b, DG-11, DG-12 | Games register bots; the command line, the agent and games in their own repositories use it |
| M6 Remote | DG-13a, DG-13b | Shards on SSH hosts give the same digest as local runs, checked by sampling |
| M7 Proof | DG-14 | Pong and Lantern tuned to stated goals, reproduced on a second machine, and the guide |

Total: 28 gated steps. Every part is pre-split so that each is expected to fit the 300-line limit with room; each lettered part has its own new test file, because a later part may not edit an earlier part's merged test file.

## New dependencies and gate changes

- **No new crate.** `png` and `serde_json` are approved; threads and processes come from `std`.
- **DG-G** adds `goals` to `FLOAT_FREE_CRATES` (a tightening; its own step right after DG-1a creates the crate, before any other `goals` step; the reviewer then sets `GATE_EPOCH` to DG-G's merged commit in a one-line follow-up commit counted as part of DG-G, as RN-7 did, PROCESS 6.1h). If SK-G (skeletal plan) merges first, the array grows from 8 to 9 entries, else from 7 to 8; whichever merges second rebases on the first. Nothing else in the gate changes.
- **New workspace members.** DG-1a needs `--allow-new-member goals`, DG-13a `--allow-new-member goals_remote`. Both start without test harness keys (the gate refuses harness, `[[test]]` and `autotests` keys in a new member's manifest), and both edit the root `Cargo.toml` members list.
- **Protected manifest edits** (each needs the reviewer's `--allow-protected-edits <path>`, listed in the step's LOG entry): DG-9a `crates/agent/Cargo.toml` and `crates/app/Cargo.toml`; DG-9b `crates/pong/Cargo.toml`, `crates/lantern/Cargo.toml` (optional `goals` dependency and feature) and `crates/app/Cargo.toml` (turning those features on); DG-15 `crates/linterna/Cargo.toml`; DG-13b `crates/app/Cargo.toml` (`goals_remote`). DG-12 needs no manifest change.
- **Protected test edits.** DG-11 changes the agent's surface counts, so it needs `--allow-protected-edits crates/agent/tests/ui_command_count.rs` (15 command names, 15 `Command` and 12 `Response` variants) and `--allow-protected-edits crates/app/tests/mcp_ui_tool.rs` (15 tools). `agent::entry` keeps its signature (rule 25), so no existing test changes for registration. DG-P edits no test file.
- **Run counts in the gate.** Tests use at most a few thousand Corridor runs of at most 1200 ticks, so the `goals` tests add seconds, not minutes, to the gate; DG-5b's LOG entry records the test time.
- **Shared files.** Each step that adds a module adds one `mod` line to `crates/goals/src/lib.rs`; parallel steps touching it rebase over each other's one-line change. `crates/app/src/cli.rs` is also edited by the rollback plan's pending RN-25, RN-30a and RN-32; DG-10a and DG-13b rebase on whatever of those has merged and keep their own subcommand table entries in one block.

## Parallel lanes

```
Lane G (game)         DG-P                                    (any time; needed by DG-3a)
Lane F (file, skill)  DG-1a -> DG-G -> DG-1b ;  after DG-G: DG-2a -> DG-2b
Lane R (runs)         after DG-P, DG-1b and DG-2a: DG-3a -> DG-3b -> DG-5a -> DG-5b
Lane S (stats)        after DG-G: DG-4a -> DG-4b                (stats files only)
Lane T (tune)         after DG-4b and DG-5b: DG-6a -> DG-6b
Lane P (report)       after DG-6b: DG-7a -> DG-7b ;  after DG-7a: DG-8a -> DG-8b
Lane I (integration)  after DG-3b: DG-15 ;  after DG-15 and DG-5b: DG-9a -> DG-9b ;
                      after DG-9b and DG-7b: DG-10a -> DG-10b -> DG-11 -> DG-12 (DG-12 also after DG-8b)
Lane X (remote)       after DG-5b: DG-13a ;  after DG-13a and DG-12: DG-13b
Lane Z (proof)        after DG-2b and DG-13b: DG-14
```

Steps in different lanes touch different files, so they can run in separate worktrees at once; within a lane each step starts from the merged tip of the step before it (PROCESS 6.1 item 4). DG-4a needs only `RunRecord`, which DG-1a defines, so statistics are written beside the run loop. Every step that edits `crates/app` (DG-9a, DG-9b, DG-10a, DG-10b, DG-11, DG-12, DG-13b) is in one chain in the diagram, so none of them runs beside another.

## Steps

Each step lists: goal; files; the first failing test (new test files, so red on the parent by missing items unless stated); done when; depends on.

**Size.** The gate refuses a step over 300 changed lines of engine source. Every part here is sized to fit; an implementer who finds one will not fit splits it further into lettered parts, each with its own failing test and LOG entry, before writing it. Existing test files are immutable.

### M1 File and skill

**DG-P Game seams.**
- Goal: rule 8a: `Condition::eval` and `Condition::check` (the private `matches` and `validate_for_eval` made public under these names, RQ's functions calling them); `Session::unrecorded` and `SessionError::Unrecorded` (a flag that skips the three log pushes and every snapshot, including `build`'s tick-0 one and `with_state`'s, keeps the last tick's events in a `last` field, makes `try_record`, `seek` and `seek_with` refuse and `record` panic).
- Files: `crates/game/src/query.rs`, `crates/game/src/session.rs` (which defines `SessionError`), `crates/agent/src/registry.rs` (the new arm in its `SessionError` match).
- First failing test: `crates/game/tests/unrecorded_session.rs` (test 0, with its own small game in the file, so no new dev-dependency).
- Done: test passes; every existing `game` test and replay unchanged.
- Depends on: nothing.

**DG-1a The `goals` crate and the file types.**
- Goal: rules 1 and 3's types: the seam's file types with serde (unknown fields refused), `GoalsError`, `RunRecord`, `Candidate`, `ParamSpec` and its grid; the crate skeleton (`forbid(unsafe_code)`, `[lints] workspace = true`).
- Files: `crates/goals/Cargo.toml` (with every dependency the crate will need: `game`, `fixed`, `serde`, `serde_json`, `schemars`, `thiserror`, `png`, and `proptest` as a dev-dependency, so no later step edits it), `src/lib.rs`, `src/file.rs`, `src/error.rs`, `src/record.rs`; root `Cargo.toml` members.
- First failing test: `crates/goals/tests/goals_file_types.rs`: the format example parses; an unknown field is refused; grids enumerate.
- Done: test passes; `--allow-new-member goals`.
- Depends on: nothing.

**DG-G `goals` is float-free.**
- Goal: add `goals` to `FLOAT_FREE_CRATES`; the reviewer's `GATE_EPOCH` follow-up commit.
- Files: `xtask/src/gate/checks/static_checks.rs`.
- First failing test: `xtask/tests/gate_goals_is_float_free.rs`.
- Done: test passes; one canary gate after merge passes (memory: gate change canary).
- Depends on: DG-1a.

**DG-1b Resolving and validating the file.**
- Goal: rules 1 and 2: `ResolvedFile` with defaults and unit conversion, validation listing every problem (game-specific checks through a `&dyn Fn(&GoalsFile) -> Result<(), Vec<GoalsError>>` here, wired to `GoalRunner::check` in DG-3b); `docs/goals-format.md` with an example and every field.
- Files: `crates/goals/src/resolve.rs` (new), `src/lib.rs`; `docs/goals-format.md`.
- First failing test: `crates/goals/tests/goals_file.rs` (tests 1, 2).
- Done: tests pass.
- Depends on: DG-G.

**DG-2a The skill layer.**
- Goal: rule 6 without accuracy: `SkillProfile`, `Hands`, `Skilled` with `accepted` and `output` kept apart, reaction, hesitation and hold, missed presses with the `suppressed` mask, hands, the draw order; `perfect`.
- Files: `crates/goals/src/skill.rs` (new), `src/lib.rs`.
- First failing test: `crates/goals/tests/skill.rs` (tests 3, 4, 6; test 5's missed-press and hands cases). Test 4's "one acceptance" case uses a high miss rate here; its aim-error twin belongs to DG-2b.
- Done: tests pass.
- Depends on: DG-G.

**DG-2b Accuracy and presets.**
- Goal: rule 6's accuracy stage (axis quantization, aim turn, partial re-turning) and rule 7's presets with their values and sources in the LOG and in `docs/goals-format.md`.
- Files: `crates/goals/src/accuracy.rs` (new), `src/presets.rs` (new), `src/skill.rs`; `docs/goals-format.md`.
- First failing test: `crates/goals/tests/skill_accuracy.rs` (test 5's accuracy cases, including the aim-error "one acceptance" case and the `one_at_a_time` axis case; presets resolve by name and `novice-2`-style naming is documented).
- Done: tests pass.
- Depends on: DG-2a.

### M2 Runs and numbers

**DG-3a Bots, Corridor and the run loop.**
- Goal: rules 4, 5 (the bot side), 8 and 9: `Intent`, `Bot` (with the slot), seeds, the run loop over `Session::unrecorded` with stops, `check_every` and the tick index; `goals::conformance::Corridor` and `CorridorBot`.
- Files: `crates/goals/src/bot.rs`, `src/run.rs`, `src/conformance/mod.rs`, `src/conformance/corridor.rs` (all new), `src/lib.rs`.
- First failing test: `crates/goals/tests/runs.rs` (tests 7, 8).
- Done: tests pass.
- Depends on: DG-P, DG-1b, DG-2a.

**DG-3b Metrics, positions and the runner.**
- Goal: rules 10 and 11: metric extraction and positions in the run loop; `GoalRunner` and `const fn runner::<G, B>` with `check`, `accepts`, `run_item`, `replay` and `query`; DG-1b's checker wired to `check`.
- Files: `crates/goals/src/metrics.rs` (new), `src/runner.rs` (new), `src/run.rs`.
- First failing test: `crates/goals/tests/metrics.rs` (test 9).
- Done: test passes.
- Depends on: DG-3a.

**DG-4a Percentiles, censoring and means.**
- Goal: rules 12 and 13: nearest-rank percentiles, `NotReached`, `Open` bounds, order-statistic ranks in integers, missing values, means with their approximate interval.
- Files: `crates/goals/src/stats.rs` (new), `src/lib.rs`; committed expected values under `crates/goals/tests/data/` (computed offline with exact rational arithmetic; the method and inputs are described in the LOG, the script is not committed as code).
- First failing test: `crates/goals/tests/stats.rs` (test 11).
- Done: test passes.
- Depends on: DG-G.

**DG-4b Rates, status and loss.**
- Goal: rules 14 to 16: rates with Wilson intervals, status with `Open`, `NotReached` and `NoData`, loss and tie-breaking.
- Files: `crates/goals/src/rates.rs` (new), `src/status.rs` (new); data under `crates/goals/tests/data/`.
- First failing test: `crates/goals/tests/status.rs` (tests 12, 13).
- Done: tests pass.
- Depends on: DG-4a.

**DG-5a The local executor.**
- Goal: rule 17: `Executor`, `Batch`, `LocalPool` with scoped threads, an atomic counter, per-item slots, panic capture and the lowest-failing-index rule.
- Files: `crates/goals/src/exec.rs` (new), `src/lib.rs`.
- First failing test: `crates/goals/tests/executor.rs` (tests 14's job-count half, 15).
- Done: tests pass.
- Depends on: DG-3b.

**DG-5b Evaluations.**
- Goal: rules 5 and 20: `evaluate` (records, goal results, loss), the digest's byte encoding, the determinism re-check, `goals::conformance::executor` (the suite any executor runs).
- Files: `crates/goals/src/evaluate.rs` (new), `src/digest.rs` (new), `src/conformance/executor.rs` (new).
- First failing test: `crates/goals/tests/evaluate.rs` (tests 10, 14's digest half, 16).
- Done: tests pass; the LOG records the `goals` test time in the gate.
- Depends on: DG-5a, DG-4b.

### M3 Search

**DG-6a The search.**
- Goal: rule 22: grids, the sweep and ordering, the pattern search with same-range comparisons from record prefixes, clamped moves, halving, the evaluation cache.
- Files: `crates/goals/src/tune.rs` (new), `src/lib.rs`.
- First failing test: `crates/goals/tests/tune.rs` (test 18 without its budget clause; test 19's determinism and clamping cases).
- Done: tests pass.
- Depends on: DG-4b, DG-5b.

**DG-6b Budget, held-out and the search log.**
- Goal: rules 22a and 24: budget accounting with the held-out reserve and the validation minimum, the held-out confirmation, `TuneResult` and the search log with cache marks.
- Files: `crates/goals/src/budget.rs` (new), `src/search_log.rs` (new), `src/tune.rs`.
- First failing test: `crates/goals/tests/tune_budget.rs` (test 18's budget clause, test 19's budget cases, test 20).
- Done: tests pass.
- Depends on: DG-6a.

### M4 Report

**DG-7a The report and reproduce.**
- Goal: rule 20: `Report` with provenance passed in by the caller (commits, dirty flags or `"unknown"`, so `goals` spawns no processes), goal tables before and after, the search log, the held-out evaluation, the `timing` section; `report.json` and `report.md`; `reproduce` as a library function naming the first differing run.
- Files: `crates/goals/src/report.rs` (new), `src/report_md.rs` (new), `src/lib.rs`.
- First failing test: `crates/goals/tests/report.rs` (test 21 without kept replays).
- Done: test passes.
- Depends on: DG-6b (the report's test needs a tune with its search log and held-out evaluation).

**DG-7b Kept replays.**
- Goal: rule 19: selection per profile, re-runs through `GoalRunner::replay` with the hash check, the 64 cap, paths and reasons in the report.
- Files: `crates/goals/src/keep.rs` (new), `src/report.rs`.
- First failing test: `crates/goals/tests/kept_replays.rs` (test 21's replay cases).
- Done: test passes.
- Depends on: DG-7a.

**DG-8a Heat maps.**
- Goal: rule 18's binning, bounds, JSON and PNG.
- Files: `crates/goals/src/heat.rs` (new), `src/lib.rs`.
- First failing test: `crates/goals/tests/heat_maps.rs` (test 22's heat-map cases).
- Done: test passes.
- Depends on: DG-7a.

**DG-8b Difficulty curves.**
- Goal: rule 18's survival curves with sampling, stop reasons per progress value, CSV and SVG.
- Files: `crates/goals/src/curve.rs` (new), `src/svg.rs` (new).
- First failing test: `crates/goals/tests/curves.rs` (test 22's curve cases).
- Done: test passes.
- Depends on: DG-8a.

### M5 Integration

**DG-15 The facade.**
- Goal: rule 28: the `goals` feature (default on), `linterna::goals`, prelude entries.
- Files: `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`.
- First failing test: `crates/linterna/tests/goals_facade.rs` (test 26).
- Done: test passes; `cargo check -p linterna --no-default-features` builds.
- Depends on: DG-3b.

**DG-9a Registration.**
- Goal: rule 25's plumbing: `Registered::bots` and its `const fn` builder, `GameEntry::bots` filled by `Catalog::agent_registry`, `Catalog::bot`, the agent's `games` listing bots and omitting the field when there are none (so the documented `games` answer, which has no bots until DG-9b, still matches and `front_end_parity` passes).
- Files: `crates/app/src/registry.rs`, `crates/app/Cargo.toml`, `crates/agent/src/registry.rs` (or wherever `GameEntry` lives), `crates/agent/Cargo.toml`.
- First failing test: `crates/app/tests/goal_bot_registry.rs` (test 23's scratch-game case through `Catalog::bot` with Corridor and `CorridorBot`).
- Done: test passes.
- Depends on: DG-15, DG-5b.

**DG-9b The first bots.**
- Goal: `PongTracker` (from `pong::bot`, its own delay 0) and `LanternPathfinder` (from `lantern::bot::next_cell`) implementing `Bot` behind each crate's own `goals` feature (default off, turned on by `app`, so the `web` build stays without `goals`), registered in `const GAMES`; the `games` example response in `docs/AGENT-INTERFACE.md` updated with the bots.
- Files: `crates/pong/src/goal_bot.rs` (new), `crates/pong/src/lib.rs`, `crates/pong/Cargo.toml`, `crates/lantern/src/goal_bot.rs` (new), `crates/lantern/src/lib.rs`, `crates/lantern/Cargo.toml`, `crates/app/src/registry.rs`.
- First failing test: `crates/app/tests/goal_bots_registered.rs` (test 23's Pong and Lantern cases).
- Done: test passes; `crates/app/tests/front_end_parity.rs` passes with the updated example; every existing Pong and Lantern replay and test unchanged (the bots are new types; the games' rules do not change).
- Depends on: DG-9a.

**DG-10a The command line: evaluate and reproduce.**
- Goal: rule 26's `evaluate` and `reproduce`, provenance from `git` (or `"unknown"`), output folders, progress on stderr and the report path last on stdout.
- Files: `crates/app/src/cli.rs`, `crates/app/src/goals_cmd.rs` (new), `crates/app/src/lib.rs` (the module line).
- First failing test: `crates/app/tests/goals_cli.rs` (test 24's `evaluate` and `reproduce` cases).
- Done: test passes.
- Depends on: DG-9b, DG-6b, DG-7b.

**DG-10b The command line: tune, query and bench.**
- Goal: rule 26's `tune` and `query`, and `--bench` (rule 30's figures).
- Files: `crates/app/src/goals_cmd.rs`, `crates/app/src/cli.rs`.
- First failing test: `crates/app/tests/goals_cli_tune.rs` (test 24's `tune` and `query` cases).
- Done: test passes.
- Depends on: DG-10a.

**DG-11 The agent tool.**
- Goal: rule 27: the `goals` command and MCP tool, a path or an inline goals document, the deterministic output folder, the 20,000-run cap counted with the held-out reserve, the returned table and kept replays with no timing; the two count tests updated; a small inline Pong `evaluate` example (16 runs, `max_seconds` 5, so the three debug-build runs in `front_end_parity` stay fast) with its exact response in `docs/AGENT-INTERFACE.md`.
- Files: `crates/agent/src/command.rs`, `crates/agent/src/engine.rs`, `crates/agent/src/parse.rs`, `crates/app/src/mcp.rs`; `crates/agent/tests/ui_command_count.rs` and `crates/app/tests/mcp_ui_tool.rs` (protected edits, counts only).
- First failing test: `crates/agent/tests/goals_command.rs` (test 25).
- Done: test passes; `crates/app/tests/front_end_parity.rs` passes with the new example (it runs every documented command through the library, the REPL and MCP in empty roots and compares the answers); the MCP tool list in `docs/AGENT-INTERFACE.md` gains `goals`.
- Depends on: DG-10b.

**DG-12 Heat maps over captures.**
- Goal: rule 18's `over_capture`: capture the base config at tick 0 headlessly, map cells through the game's `view`, composite the heat PNG.
- Files: `crates/app/src/goals_overlay.rs` (new), `crates/app/src/goals_cmd.rs`.
- First failing test: `crates/app/tests/goals_overlay.rs`: for Corridor (registered in the test's own catalog), the composited image's pixel at a scripted death position carries the ramp's top colour (lavapipe in the gate).
- Done: test passes.
- Depends on: DG-8b, DG-11.

### M6 Remote

**DG-13a The worker protocol.**
- Goal: rule 21's worker side: the `goals_remote` crate, `worker::serve` (resolved file and shard as JSON on stdin, `LGW1` lines and the `END` line on stdout), the coordinator's line reader that ignores unprefixed lines and checks the count.
- Files: `crates/goals_remote/Cargo.toml`, `src/lib.rs`, `src/worker.rs`, `src/frame.rs` (all new); root `Cargo.toml` members.
- First failing test: `crates/goals_remote/tests/worker_protocol.rs`: `serve` over in-memory pipes gives the same records as `LocalPool`; framing cases (unprefixed lines, missing `END`, wrong count).
- Done: test passes; `--allow-new-member goals_remote`.
- Depends on: DG-5b.

**DG-13b The SSH executor.**
- Goal: rule 21's coordinator: `SshExecutor` with weighted contiguous shards, the provenance check over `ssh` (`git rev-parse`, `git status --porcelain`), post-hoc sampled verification, failed-host fallback and timeouts; `linterna goals worker`; `--remote hosts.json` on `tune` and `evaluate`; a hosts file example in `docs/goals-format.md` with the Hetzner line commented out pending open decision 2.
- Files: `crates/goals_remote/src/ssh.rs` (new), `src/lib.rs`; `crates/app/src/goals_cmd.rs`, `crates/app/src/cli.rs`, `crates/app/Cargo.toml`; `docs/goals-format.md`.
- First failing test: `crates/goals_remote/tests/ssh_executor.rs` (test 17). No network and no extra target: the host command is configurable, and the test sets it to re-run its own test binary (`std::env::current_exe()` with `--exact <worker test name> --nocapture`), where that test acts as the worker when an environment variable is set; the `LGW1` prefix keeps the harness's own lines out of the records. The provenance commands are configurable the same way, so the test fakes a matching, a different and a dirty checkout. The LOG entry documents the pattern.
- Done: test passes.
- Depends on: DG-13a, DG-12.

### M7 Proof

**DG-14 Pong and Lantern tuned, and the guide.**
- Goal: `crates/pong/pong.goals.json` (for example: a novice wins between 20 and 40 percent of points against the in-game bot; an expert wins most matches; a one-handed player returns at least half of the serves; parameters `bot_reaction_ticks` and `bot_speed`) and `crates/lantern/lantern.goals.json` (for example: the median novice escape between 60 and 120 seconds; under 30 percent of novice runs caught in the first 20 seconds; parameters the wanderers' count and speed), each tuned with the report's figures, heat maps and curves recorded in the LOG; `reproduce` run on a second machine (the iMac, or the Hetzner box per open decision 2); the bench figures; a "Design by goals" section in `docs/GUIDE.md` (writing a bot, a goals file, reading a report, the intent-delay note of decision 2, the missed-press retry note). Whether the tuned values replace the games' defaults is the owner's call; the step proposes them and changes no default.
- Files: the two goals files, `docs/GUIDE.md`.
- First failing test: `crates/app/tests/goals_files_validate.rs`: both committed files, read with `std::fs` from `env!("CARGO_MANIFEST_DIR")/../pong/pong.goals.json` and the Lantern path (missing files are the red state), resolve against the registered games, and a 32-run evaluation of each runs.
- Done: test passes; reports summarized in the LOG with their digests.
- Depends on: DG-2b, DG-13b (which comes after DG-11 and DG-12).

### Later (not in this plan's count)

- Goals files and bots for the games in their own repositories (Survival's three bots and its "survives night 1, dies by day 5" target are the obvious first; Garland's level bot), done in those repositories once the engine pin includes DG-15.
- A smarter search behind `tune` (Bayesian or evolutionary), kept reproducible.
- An on-demand report viewer tool.
- Goals over generated content (levels proven beatable), the research item in the killer-features list.

## Risks

- **Bad bots, bad numbers.** A bot that plays worse or better than a person at the same profile skews everything. The report names the bot, the guide says how to sanity-check one (its `perfect` profile should rarely fail), and a developer can compare a profile's numbers with recorded human runs later.
- **Game panics or loops.** Every run has a tick limit; a panic stops the evaluation with the run's seeds, so it reproduces in one command.
- **Noise near the target.** Uncertain goals tell the developer to raise `runs_per_eval`; the held-out confirmation catches a search that fit noise.
- **Shared gate box.** Remote runs compete with gates; open decision 2 settles where they run, and the `heavy` wrapper keeps gates first.

## Review rounds

Recorded below after each adversarial review.

- **Round 1 (2026-12-17): rejected, 3 blockers, 12 majors, 6 minors.** Blockers: the skill layer detected changes against its own degraded output, so aim error and missed presses re-triggered changes (now `accepted` and `output` are kept apart, with a `suppressed` mask and a fixed draw order); DG-11 broke two immutable agent-surface count tests (now named with `--allow-protected-edits`); `Condition::matches` and `validate_for_eval` are private (now DG-P, a `game` step that makes them public as `eval` and `check` and adds `Session::unrecorded`, since `Session` always records). Majors fixed: order-statistic bounds out of range are `Open` or `NotReached`, not clamped, and the method is labeled approximate; "not reached" is a value above the tick limit in status and loss; `Mean` gets an interval and missing values are counted; the tuner compares on the same range from record prefixes, defines spread, grid length and clamping, skips fixed parameters and caches evaluations; the budget counts every evaluation with a held-out reserve and a validation minimum; the digest's byte encoding is spelled out; provenance comes from `git` by the caller, `"unknown"` otherwise, and remote hosts are checked for commit and clean tree before work; the remote sample is chosen after the shard returns and guards against accidents; worker output is framed with `LGW1` and an `END` count; registration fits the `const GAMES` registry with a `Copy` `GoalRunner` whose fields are listed; `Bot::start` receives its slot. Minors fixed: DG-1, DG-2, DG-3, DG-4, DG-5, DG-6, DG-7, DG-8, DG-9, DG-10 and DG-13 pre-split with a test file per part; lanes match dependencies; `lib.rs` and `cli.rs` collisions named; DG-14 reads files with `std::fs`; DG-13's and DG-12's manifests listed; the lowest failing item is reported; axis accuracy semantics defined; `check_every` defaults to 6; the tick index is defined; rule 29 names the gate change; held-out runs are fixed by the seed and the report says so; the agent cap counts the held-out reserve; wall-clock fields live only under `timing`.
- **Round 2 (2026-12-17): rejected, 2 blockers, 8 majors, 14 minors.** Blockers: DG-11 could not pass the immutable `front_end_parity` test, which runs every documented agent command in empty roots through three front ends (now `goals` takes an inline document, the output folder is named by digest, the response has no timing, DG-11 documents an example and DG-9b updates the `games` example); rule 8a did not match `Session` (now `try_record`, `seek` and `seek_with` refuse, `record` panics, no `fork`, a `last` field keeps the tick's events, the agent's `SessionError` match is listed, and test 0 uses its own game). Majors fixed: `one_at_a_time` no longer freezes the axis (a `turned` reference before misses and hands); aim turns in `i64` and saturates; rule 16's `NotReached` loss follows the formula; test 4's aim-error case moved to DG-2b; `hosts.json` instead of TOML; `Fx` grids in scaled-decimal integers; DG-7a depends on DG-6b; the `app` steps form one chain. Minors fixed: stream constants and encoding details; interval edge cases (lower rank among censored runs, `Open` versus `NotReached`, ceil of the root, `n < 2`, value bounds for means, ticks from 1); run counts for rule 15; condition errors and tick 0; tie order shared by rules 16 and 22, and confirmation charges only the new runs; quantization test angles at the real thresholds; positions in one raw scale; the replay cap's order and the final evaluation; `--runs` bounded; test 18's budget clause in DG-6b; `Catalog::bot` leaks its `Vec`; bots behind a `goals` feature so the web build is unchanged; rule 29 lists every surface change; profile limits.
- **Round 3 (2026-12-17): accepted with minors, 0 blockers, 5 majors, 14 minors.** Every round 2 fix held against the code. The majors were one-line text fixes, made without another round per the owner's cap: DG-9a omits an empty `bots` field so `front_end_parity` keeps passing until DG-9b updates the example; `goals` lists `schemars` (and `png`) in DG-1a's manifest, so no later protected edit; `agent::entry` and `Registered::agent` keep their signatures and `Catalog::agent_registry` fills `bots`; all slots of a file name one bot; a re-run overwrites a report that differs only in `timing` and `provenance`. Minors fixed: DG-P's wording and both stray snapshots; `Skilled`'s `turned` and `R`, `TickProfile`, `ParamSpec::encoding`, `unrecorded`'s config type; the inline document's folder stem; agent provenance; the median tie; test 11's censored case; test 23 through `Catalog::builtin()`; `Catalog::bot`'s leak and game check; test 0's copied conditions; DG-10a's `lib.rs`; a small parity example; `--set` in the syntax; aim under one hand.
