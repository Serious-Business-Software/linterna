# Linterna rewind, change, branch contract (RB)

## Purpose and scope

Take a recorded run, change one thing, re-simulate, and say exactly where and how the two futures part. A developer or an agent asks "did my tweak change anything before tick N?", "what is different at the moment the ball is served?", or "what if the player had pressed jump at tick 300?", and gets one answer: the first tick the runs differ, and a diff of named state (RFC 6901 JSON pointers) at the ticks asked for. Only a deterministic engine can answer this cheaply and exactly, because the unchanged run re-simulates bit for bit.

The contract covers: what a change is (config overrides and replacement inputs), how the base and the branch are run, what counts as a divergence and at which tick it is reported, the state diff, the limits, the agent command `branch` (library, REPL and MCP) and the command line `linterna game-branch`.

Outside this contract, for later: code changes (comparing a replay across two builds, which needs a state dump from the first build), mid-run config changes (configs are read only at `init`, see rule 3), event-anchored diff ticks resolved separately in each run, the in-window scrub bar (moment-links design, section 2) and an on-demand viewer for the report.

## Current path (checked 2026-12-19 on `develop` 0cd71353)

- `Game::Config` is fixed at `init` (`Game::init(config, seed)`); `tick(state, inputs, ctx)` never sees it, so any tunable that matters is copied into the state (Pong keeps `params` in `PongState` and hashes them). `game::overrides::apply_overrides` replaces config values by pointer, refusing a pointer the config lacks ([overrides](../../../crates/game/src/overrides.rs)). A session stores its config JSON as given, so a replay opened with a partial config (`{"win_score": 3}`, the rest from `#[serde(default)]`) records only those keys.
- `Session<G>` records inputs, hashes and events, keeps snapshots, and `seek` puts it at any recorded tick; stepping after a seek replaces the recorded future, but until then `record()` holds the whole recorded run, the future after the current tick included. Tick `N` is the state after `N` steps: `hash`, `seek`, `state` and `load` all use it ([session](../../../crates/game/src/session.rs)).
- `GameReplay { version, game, config, seed, inputs, hashes, events, event_positions, launch }`; `hashes[t]` and `events[t]` belong to the step from tick `t` to `t + 1` ([replay](../../../crates/game/src/replay.rs)).
- The agent's type-erased `DynSession` has `step`, `hash`, `last_events`, `state_json`, `fork`, `seek`, `record`, `ui_rejection` and `relaunch`; `GameEntry::open` opens a recorded session from config JSON and a seed, and `GameEntry::default_config` is the default config's JSON text ([registry](../../../crates/agent/src/registry.rs)). `verify` checks a replay file's lengths and hash format and re-runs it, reporting `tick: t` for the first step `t` whose hash (checked first) or events differ: the step index, so the differing state is tick `t + 1` ([engine](../../../crates/agent/src/engine.rs)). No agent path creates a resumed session.
- Limits: `MAX_STEP_TICKS` 1,000,000 per call and `MAX_SEEK_TICK` 10,000,000 in all; `run_ticks` reports progress every 1,000 ticks and stops on a cancel. Paths resolve inside the root. Command-line errors exit 1.
- The protocol has 16 commands and 13 responses; the existing test files `crates/agent/tests/ui_command_count.rs` and `crates/app/tests/mcp_ui_tool.rs` pin those counts (edited only with `--allow-protected-edits`), and `docs/AGENT-INTERFACE.md` examples run through all three front ends in `crates/app/tests/front_end_parity.rs`. The replay-queries lane (RQ) adds a `query` command in parallel; whichever lands second bumps the counts again.

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `game` | `game::state_diff`: the JSON state diff (rules 11 to 14) | none |
| `agent` | `agent::branch`: the change, the lockstep run and the report (rules 1 to 10, 15 to 18); the `branch` command and `branched` response | none |
| `app` | The MCP tool and its instructions, `linterna game-branch` (rule 19) | none |

## The seam

```rust
// game::state_diff
struct Change {
    pointer: String,                 // RFC 6901, "" is the whole state
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<Value>,             // None: absent in the base state
    #[serde(default, skip_serializing_if = "Option::is_none")]
    branch: Option<Value>,           // None: absent in the branch state
}
struct StateDiff {
    changes: Vec<Change>,            // at most `limit` (rule 14), in the order of rule 12
    count: u32,                      // every change found, saturating at u32::MAX
    truncated: bool,                 // count > changes.len()
}
const MAX_DIFF_ENTRIES: usize = 64;
const MAX_VALUE_BYTES: usize = 1024;
fn diff(base: &Value, branch: &Value, watch: &[String], ignore: &[String], limit: usize) -> StateDiff;

// agent::branch
struct BranchSpec {
    sets: Vec<String>,               // config overrides, applied at init (rule 3)
    at: u32,                         // first tick whose step uses replacement inputs
    inputs: Option<StepInputs>,      // replacement inputs (rule 4)
    ticks: Option<u32>,              // replacement window length
    until: Option<u32>,              // last tick compared; default the replay's length
    diff_at: Vec<u32>,               // ticks to diff (rule 9)
    watch: Vec<String>,              // compare only these subtrees (rule 8a)
    ignore: Vec<String>,             // never compare these subtrees (rule 8a)
    ignore_initial: bool,            // also ignore what differs at tick 0 (rule 8b)
}
struct BranchReport { game, at, until, base_diverged, first_divergence, base_hash, branch_hash, diffs, ui_rejected }
fn run(entry: &GameEntry, replay: &GameReplay, spec: &BranchSpec, progress: &dyn Progress)
    -> Result<(BranchReport, Box<dyn DynSession>), AgentError>;
```

`Response::Branched` is `BranchReport` (`#[serde(flatten)]`) plus `session`. The agent command and its answer (field order is the JSON order):

```json
{"command": "branch", "path": "runs/a.json", "at": 300, "inputs": {"players": [{"buttons": 1}]}, "ticks": 10,
 "sets": ["/ball_speed=\"14\""], "until": 900, "diff_at": [600], "watch": ["/ball"], "ignore": [],
 "ignore_initial": false, "keep": false}
```

```json
{"response": "branched", "game": "pong", "at": 300, "until": 900,
 "base_diverged": null,
 "first_divergence": {"tick": 47, "what": "state"},
 "base_hash": "…", "branch_hash": "…",
 "diffs": [{"tick": 47, "diff": {"changes": [{"pointer": "/ball/0", "base": 13107, "branch": 15291}], "count": 1, "truncated": false}},
           {"tick": 600, "diff": {…}}],
 "session": null}
```

`path` names a replay file; `session` names an open session instead (exactly one of the two). Every other field is optional. `keep: true` keeps the branch as a new session, named in `session`. `ui_rejected` is omitted when empty.

## Rules

### The change

1. **Source.** The base is a replay: the file at `path` (resolved inside the root, read and checked as `verify` checks it: a supported version, a registered game, inputs, hashes and events of equal length, every hash 16 hex digits; else `Replay`) or `record()` of the open session `session`, which is left unchanged. A session's replay is its whole recorded run, so after a `seek` back the default `until` is the recorded length, not the session's tick. Neither or both of `path` and `session` is `BadInputs`.
2. **What may change.** A branch may change the config (`sets`), the inputs over one window (`inputs`), both, or nothing. Nothing changed is allowed and answers `first_divergence: null` for a deterministic game: it is the self-check.
3. **Config changes start at tick 0.** The replay's config is first completed: every top-level key it lacks is taken from the game's default config (`GameEntry::default_config`), so a replay opened with a partial config takes overrides of every field the default names. Only top-level keys are filled, never merged inside a value, so enums and maps keep exactly what the replay holds; this relies on the default config naming what `Config::default()` would (true of every engine game today). Each `sets` item is then `<pointer>=<json>`, applied in order with `apply_overrides`, and the branch opens from that config with the replay's seed and launch context. A bad item is `BadConfig` naming it; a config the game refuses is the game's `BadConfig`. The base always opens from the replay's config exactly as recorded. Configs are read only at `init`, so a config change is present from tick 0 and cannot start later: `at > 0` with `sets` and no `inputs` is `BadInputs` saying so. With both, the config differs from tick 0 and the inputs from `at`.
4. **Input changes.** `inputs` has the shape `step` takes, with the same parsing (unknown fields refused, widget names resolved as `step` resolves them): one `Inputs` held for `ticks` ticks (`ticks` required, at least 1), or a list of one per tick (`ticks`, when given, must equal its length; an empty list is `BadInputs`). `ticks` without `inputs` is `BadInputs`. `{"navigate": ..}` is `BadInputs` here, because it needs the state at each tick. The window is ticks `at .. at + n`: the branch's step `t` uses the replacement for `t` in the window and the replay's recorded input otherwise, so the recorded inputs continue after the window. Replacement inputs are clamped and checked by the session as `step` does, and every replacement UI action the branch drops is listed in `ui_rejected` as `{"tick", "reason"}`, as `step` lists them. Only steps inside the window are listed, so the answer does not depend on the path of rule 6.
5. **Range and limits.** Checked in this order, before any step: the replay's length and `until`, when given, must be at most `MAX_STEP_TICKS` (1,000,000; `Limit`), since both runs are recorded sessions; then `until` (default the replay's length) must satisfy `at <= until <= length`, and an input window must end at or before `until` (`BadInputs` naming the bound).

### The run

6. **Two runs in lockstep.** The base steps the replay's inputs; the branch steps its own (rules 3 and 4). Both run from tick 0 to `until`, one step each in turn, so no per-tick history is kept beyond the two sessions' own records and the diffs asked for. When there are no `sets`, the runs are identical before `at`, so one session runs to `at` and is forked; the answer is the same either way.
7. **The base checks itself.** Each base step's hash and events are compared with the replay's `hashes[t]` and `events[t]`. The first mismatch is reported as `base_diverged: {"tick", "what"}` (rule 8's convention, `what` being `"hash"` or `"events"`) and the run goes on; it means this build no longer reproduces the recording, so the branch is compared against what this build does, not what was recorded. `null` when the base reproduces.
8. **The divergence and its tick (hash mode).** `first_divergence` is the smallest tick `N` in `0..=until` where the runs differ. With `watch` and `ignore` empty and `ignore_initial` false (hash mode) that is `{"tick": N, "what": "hash"}` when the state hashes at tick `N` differ (checked first), or `{"tick": N, "what": "events"}` when the hashes match but the events of the step from `N - 1` to `N` differ. `N = 0` means the initial states differ, which every config change that matters causes in hash mode, since the tuning lives in the state. `null` when the runs agree through `until`. The tick is a state tick, the one `seek`, `state` and `load` take, so `state` at tick `N` of a kept branch shows the difference. It is `verify`'s step index plus one; the step that caused it ran from `N - 1` to `N`.
8a. **Watch and ignore (state mode).** With `watch` or `ignore` non-empty, or `ignore_initial` true, the runs are compared on `state_json` instead: `{"tick": N, "what": "state"}` at the first tick `N` where the hashes differ and `diff(base, branch, watch, ignore, 0).count > 0`, so only the watched subtrees (the whole state when `watch` is empty), minus the ignored ones, count. Events are not compared in state mode. JSON is read only on ticks whose hashes differ, so state mode costs nothing more than hash mode until the runs part. After that (from tick 0 for a config change) it serializes and diffs both states every tick, which is the real cost of state mode; RB-3 keeps the ignore list in a sorted set so the walk stays linear in the state's size. A field the game's hash leaves out (Lantern's `params.art`) therefore counts only on a tick whose hashes differ for another reason. Each list holds at most 16 pointers (`Limit`), each `""` or starting with `/` (`BadPointer`). A `watch` pointer that resolves in neither tick-0 state is `BadPointer`, listing the top-level keys of the base's tick-0 state, so a typo can never answer "nothing changed". The cost: a path that appears only later (a spawned `/enemies/5`) cannot be watched; watch its parent.
8b. **Ignore what the change itself put there.** `ignore_initial: true` computes the diff of the two tick-0 states (with `watch` and `ignore` applied, whatever the hashes, and with no limit) and adds every changed pointer to `ignore` for the whole run, so a config change is judged by its effects, not by the stored tuning value. That hides fields seeded from the config too (a Pong `ball_speed` change ignores `/speed` as well as `/params/ball_speed`). If the tick-0 diff names a whole watched root, the request is `BadInputs` naming it, since that watch could never report. With `ignore_initial`, tick 0 is always one of the `diffs`, even when empty: that entry is the tick-0 diff under the request's own `watch` and `ignore` (before the expansion), capped at `MAX_DIFF_ENTRIES`, so it shows what was ignored. Every other diff uses the expanded list.
9. **Diff ticks.** The answer has one diff for each distinct tick in `diff_at`, plus the `first_divergence` tick when there is one, plus tick 0 under rule 8b, in ascending order with no repeats. Each `diff_at` tick must be at most `until` (`BadInputs` otherwise), and `diff_at` holds at most 16 ticks (`Limit`). The diff at tick `N` compares `state_json` of both runs at tick `N` with `watch` and `ignore` applied (rule 13; tick 0 under rule 8b is the exception it names). A diff may be empty: in hash mode an events divergence, or a field the hash covers in another form than the JSON shows, leaves no JSON change.
10. **Progress and cancel.** Progress counts lockstep steps (a step of both runs, or of the shared prefix, counts once), reported every 1,000 and at the end, as `step` does. A cancel stops before the next step with `Cancelled`, naming the tick reached; nothing is kept.

### The state diff

11. **Leaves and nodes.** `diff` walks both values together. Two objects compare key by key; two arrays compare index by index; anything else compares as a whole (two equal numbers, strings, booleans or nulls match; values of different JSON types differ at that pointer). A key or index present on one side only is one change with the other side absent (`base` or `branch` omitted). An object or array that differs only inside reports its inner changes, never itself.
12. **Order.** Watched subtrees come in the order given; within each, changes come in document order: object keys sorted in byte order (whatever order the map holds them in), array indices ascending. Pointers escape `~` as `~0` and `/` as `~1`.
13. **Restriction.** With `watch` empty the whole state is compared. Otherwise only the subtrees at those pointers are, and a pointer with an ancestor anywhere in the list adds nothing of its own (ancestry is by whole segments, so `/balls` is not under `/ball`). A watched pointer absent from one side only is one change with that side omitted. Nothing at or under an `ignore` pointer is ever compared or reported, whichever side it is present on, except inside a node reported whole (a type change, or a subtree on one side only), which is reported as it is. `diff` itself does not validate pointers: a malformed one names nothing; the agent refuses such pointers first (rule 8a).
14. **Limits.** At most `limit` changes per diff are kept, the first in order (the agent uses `MAX_DIFF_ENTRIES`, 64); `count` keeps counting, and `truncated` says whether any were dropped. A side whose compact JSON is longer than `MAX_VALUE_BYTES` (1024) is replaced by `{"elided": true, "bytes": <its length>}`, so no change carries a large subtree; with at most 18 diffs (16 asked for, the divergence and tick 0) of 64 changes, an answer stays bounded. Pointers come from the game's own keys and are not cut.

### The answer

15. **Fields.** `game`; `at` and `until` as used (defaults filled in); `base_diverged`; `first_divergence`; `base_hash` and `branch_hash`, both runs' hashes at `until`; `diffs`, a list of `{"tick", "diff"}`; `ui_rejected` (omitted when empty); and `session`, the kept branch's id or `null`. The answer carries no timing and no paths.
16. **Keep.** With `keep: true` the branch session is adopted under a fresh id, at tick `until`, holding its whole recorded run, so `seek`, `state`, `fork`, `save` and `verify` work on it as on any session (its replay has the config it opened with, completed by rule 3 when `sets` is non-empty and as recorded otherwise, and the changed inputs). Without it, both runs are dropped.
17. **Determinism of the tool.** Apart from `session` (an engine counter), the answer is a pure function of the replay, the request and this build: no clocks, no randomness, no dependence on thread count or on whether the shared prefix was forked (rule 6).
18. **Errors.** Every refusal is an `AgentError` with the existing codes: `BadInputs` (source, shape, range, window), `BadConfig` (a `sets` item or the changed config), `BadPointer` (a malformed or unresolvable pointer), `Limit` (ticks, diff ticks, pointers), `Replay` (an unreadable, unsupported or inconsistent replay; a state that does not serialize, through `session_error`), `UnknownGame`, `UnknownSession`, `Path`, `Io`, `Cancelled`. No input panics.

### The front ends

19. **Library, REPL, MCP and command line.** `Command::Branch` and `Response::Branched` join the protocol (17 commands, 14 responses, before RQ's `query`; the two count tests move by one under `--allow-protected-edits`, counts only). `parse_command` gives `branch` the input parsing of `step` (rule 4). The MCP server lists a `branch` tool answering `branched`, and its instructions name it and say that a config change needs `watch`, `ignore` or `ignore_initial` to be judged by its effects. `linterna game-branch <replay> [--at N] [--set P=V]... [--inputs FILE] [--ticks N] [--until N] [--diff-at N]... [--watch P]... [--ignore P]... [--ignore-initial]` runs the same `agent::branch::run` with the root at the current directory and prints the answer as one JSON line (`--inputs` names a JSON file holding the `inputs` value; it and the replay resolve inside the root, as agent paths do). It exits 0 when the command succeeds, whatever the divergence, and 1 with the error on stderr otherwise, like every other subcommand. `docs/AGENT-INTERFACE.md` gains a `branch` section with a Pong example whose answer `front_end_parity` checks.

## Conformance tests

Each test names the rules it checks. Games are Pong and Lantern unless a scratch game is named; scratch games live in the test file.

1. **Self-check** (2, 6, 8, 15): branching a recorded Pong replay with no change answers `first_divergence: null`, `base_diverged: null`, equal `base_hash` and `branch_hash`, and no diffs unless asked; with `diff_at: [0, 300]` both diffs are empty with `count` 0.
2. **Config divergence at the right tick** (3, 8, 8a, 8b, 9): a scratch game copies config `k` into its state at init and first adds it to `/x` in the step from tick 40 to 41. `sets: ["/k=.."]` gives `{"tick": 0, "what": "hash"}` with a tick-0 diff naming `/k`; `ignore: ["/k"]` gives `{"tick": 41, "what": "state"}` with a diff naming `/x` and not `/k`; `watch: ["/x"]` and `ignore_initial: true` each give tick 41 too, the latter with a tick-0 diff naming `/k`. On a committed Pong replay, `--set /ball_speed=..` with `ignore_initial: true` diverges exactly at the tick after the first serve step (default `serve_delay_ticks` 45), that is, at the first tick where the base's `/ball` is nonzero (46 with `serve_delay_ticks` 45).
3. **Input divergence** (4, 6, 8): a Pong replay with the left paddle idle, branched at tick 300 with the paddle held up for 10 ticks, diverges at tick 301 with a diff naming `/paddle_y/0`; on a replay long enough that the base and the branch score at different ticks (the test asserts this), `watch: ["/scores"]` diverges exactly at the first tick where the two runs' `/scores` states differ (the test finds it by stepping both itself), and its diffs hold only `/scores` changes.
4. **Events-only divergence** (8): a scratch game whose events depend on an input that leaves the state unchanged reports `{"what": "events"}` at the right tick in hash mode, and no divergence in state mode.
5. **Branch equals a fresh run** (3, 4, 6, 16, 17): the kept branch's `record()` equals a session opened on the completed, changed config and stepped with the recorded inputs before `at`, the replacement inside the window and the recorded inputs after it, hash for hash; a request with a no-op `sets` item (`/win_score=7` on its default value, which takes the two-session path) answers the same as the empty request, `session` aside. On a game that declares widgets, a rejected UI action inside the window is listed in `ui_rejected` on both paths, and a recorded action outside it is not.
6. **Base check** (7): a replay with one hash altered at step 100 answers `base_diverged: {"tick": 101, "what": "hash"}`, and the rest of the answer equals the unaltered replay's; a replay with one step's events cleared answers `{"what": "events"}` at that step plus one.
7. **Partial config** (3): a Pong replay opened with `{"win_score": 3}` takes `sets: ["/ball_speed=\"14\""]`, and the kept branch's config holds both values and every other default.
8. **Session source** (1, 16): branching an open session gives the same answer as branching its saved file, after a `seek` back too (its default `until` is the recorded length), and leaves the session's tick and hash unchanged.
9. **Refusals** (1, 3, 4, 5, 8a, 9, 18): neither and both of `path` and `session`; `at > 0` with only `sets`; a held input without `ticks`; a per-tick list whose length differs from `ticks`; an empty list; a window ending past `until`; `until` past the replay; `until: 1_000_001` on a short replay (`Limit`, checked before the range); a `diff_at` tick past `until`; 17 diff ticks; a `watch` or `ignore` pointer without a leading `/`; a `watch` pointer in neither state (`BadPointer` with the top-level keys); 17 `watch` pointers; a missing `sets` pointer; a navigate input; an unknown session; a path outside the root. Each answers its error code and changes no session.
10. **Diff unit tests** (11 to 14): equal values give no change; scalars, type changes, added and removed keys, longer and shorter arrays, nested changes, `~` and `/` in keys, `watch` with a child before and after its parent (`["/ball/1", "/ball"]` gives `/ball/0` then `/ball/1`) and a sibling sharing a prefix (`/ball`, `/balls`), absent watched pointers, `ignore` inside and around `watch` and on a key present on one side only, the given order of watched subtrees, the limit with `count` and `truncated`, and elision of a side over 1024 bytes; 2,000 random pairs of JSON values from a seeded generator give a diff that is empty exactly when the values are equal, and whose pointers each resolve to the reported side.
11. **Front ends** (19): the `branch` example in `docs/AGENT-INTERFACE.md` answers the same through the library, the REPL and MCP; the protocol counts move by one; the `branch` tool's output schema in MCP has `first_divergence` and `diffs`, and `Response::Branched` round-trips through JSON; `linterna game-branch` on a Pong replay prints the library's answer and exits 0, and exits 1 on a bad `--set`.
12. **Bounded** (5, 10): a cancel from the progress callback stops the run with `Cancelled` naming the tick reached; the progress reports are those of rule 10.

## Steps

| Step | What | Tests |
| --- | --- | --- |
| RB-0 | This contract | none (docs) |
| RB-1 | `game::state_diff` | 10 |
| RB-2 | `agent::branch::run` in hash mode: validation, config completion, the fork and two-session paths, the base check, diffs at `diff_at`, `ui_rejected`, progress | 1, 3 (hash part), 5, 6, 7, 12 |
| RB-3 | State mode: `watch`, `ignore`, `ignore_initial`, pointer checks | 2, 3 (watch part), 4 |
| RB-4 | The `branch` command: session source, keep and adoption, parsing, MCP tool and instructions, the AGENT-INTERFACE section, count bumps | 8, 9, 11 (protocol and parity) |
| RB-5 | `linterna game-branch` | 11 (command line) |

Each step stays under the 300-line limit, writes its failing test first and is gated on its own. RB-4 needs `--allow-protected-edits crates/agent/tests/ui_command_count.rs crates/app/tests/mcp_ui_tool.rs`.
