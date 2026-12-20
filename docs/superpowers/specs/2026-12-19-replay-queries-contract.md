# Replay queries (contract)

Ask questions of recorded play: re-run a replay deterministically with extra observation switched on, and answer in JSON with ticks and values, plus a short text summary. Examples: where the player was stuck for more than 5 seconds, every tick the score changed, what a wanderer saw and decided at tick 1200. Lane `replay-queries`, steps `RQ-*`. The sibling lane "rewind, change, branch" (`RB-*`) shares the replay walker (rule 4) and nothing else.

## Rules

### The command

1. `query` is an agent command (library, REPL, MCP tool `query`, answered by response `queried`): `{"command": "query", "path": "run.json", "questions": [...], "from": 0, "to": 600}`. `path` is a game replay file and resolves inside the root like `verify`'s. `questions` has 1 to 32 entries. `from` and `to` are optional state ticks that bound which ticks are observed and reported (default: 0 and the replay's last tick); `from > to` or `to` past the replay's end is `bad_inputs`. The simulation always runs from tick 0 and stops after tick `to`, so ticks before `from` cost stepping time but are not observed.
2. A query writes no file and changes no session. It is read-only: two identical calls give identical answers.
3. Every malformed part is `bad_inputs` naming its field by path, such as `questions[2].stuck.seconds`. Unknown fields are refused everywhere. The order of checks: the questions' shapes and fields; then a replay that cannot be read or names an unregistered game (`replay`); then `from`, `to` and `values.at` against the replay's length (`bad_inputs`); then, when any question reads state (rule 7), `to - from` over 1,000,000 ticks is `limit`, because the state is serialized every observed tick; then the walker's checks in `verify`'s order (an unsupported version or inputs, hashes and events of different lengths is `replay`, over 10,000,000 ticks is `limit`, a malformed recorded hash anywhere is `replay`).

### Re-running

4. The replay is re-run by one shared walker (`agent::walk_replay`, also used by `verify` and open to the RB lane): it opens the replay's game with its config, seed and launch context as an unrecorded session (`DynSession::stop_recording`, a required method, so a 10,000,000-tick walk holds one tick's events, not every tick's inputs, hashes and events), calls back with the session at tick 0, then steps each recorded input in order and, after each step, compares the state hash, then the events, with the recorded ones, and calls back again if they match; the callback may end the walk early. It reports progress every 1,000 ticks and checks for a cancel before every step, as `verify` does. A divergence is reported by input index (`verify`'s tick, unchanged), which the query converts to the state tick (index `i` is state tick `i + 1`). Probes use a second entry point, `walk_replay_probed`, taking a `game::ProbeLog` (rule 9), so `walk_replay`'s signature stays as RQ-1 lands it.
5. **Queries never change the simulation.** Every tick's hash and events must equal the recording while the query observes. The first difference ends the query with `replay`, naming the state tick and what differed (`"the replay diverged at tick 313 (hash) while queried, which verify reports as tick 312; nothing was answered"`), and no results are returned. This catches every probe side effect that reaches the hash or the events; rule 9 covers the rest.
6. **Ticks.** A state tick `t` is the state after `t` inputs, the tick `load`, `seek` and `hash` use, so `load` at a reported tick opens that moment. Tick 0 is the state before any input. Events and probes produced while stepping from `t - 1` to `t` are reported at `t`. (A game's own `TickCtx::tick()` reads `t - 1` then, or its inner tick inside a shell.)
7. The state is read as the game's JSON state (`state_json`, the same value `state` returns), at most once per tick, only when some question reads state (`changed`, `stuck`, `when`, `values`), and only on ticks `max(from - 1, 0)..=to` (`changed` at `from` compares with `from - 1`). A game whose state cannot be serialized at a tick fails the query with `replay` naming that tick. Pointers are RFC 6901, written as `state` takes them; `changed` and `stuck` refuse the root pointer `""`. A pointer whose first reference token is exactly `@input` reads the replay's recorded inputs instead of the state: at tick `t` it reads the rest of the pointer in `serde_json::to_value(&replay.inputs[t - 1])`, which always has four `players`, each with `axis` and `buttons`, and has `mouse`, `ui`, `net` and `aim` only when the recording has them; at tick 0 every `/@input` value is missing. So "stuck while pushing right" is `while: "/@input/players/0/axis/0 == 1"`. A missing value makes a condition false and reads as `null` for `changed`, so `changed` on an `/@input` pointer reports tick 1 when the first input has a value there. A question that reads only `/@input` pointers does not read state (no serialization, no 1,000,000-tick limit). A game state key named `@input` cannot be read. (Inside a shell's replay phase the inner game sees its own recorded inputs, not these.)

### Probes

8. A game publishes decision details with `TickCtx::probe(kind, id, value)`: `kind` a `&'static str` such as `"wanderer.step"`, `id` a `u32` (which wanderer), and `value` an `Fn() -> serde_json::Value` closure, such as `|| json!({"at": at, "target": target, "chose": to})`.
9. The closure runs only while a query asking about that probe observes the tick: `Session::step_probed(inputs, &mut ProbeLog)`. A `game::ProbeLog` is moved into `TickCtx` for the step and out again (and through `at_seed_tick`, as the profiler is). It holds one filter per `probes` question, `(kind, id)` with either left out meaning any, and each filter's matches for the tick. `probe` scans the filters (at most 32, comparing the kind's text) and calls the closure once if any filter still has room, giving the value to each such filter; a filter that is full, or whose question can list no more matches (rule 18), only counts the probe (as dropped, or as an unlisted match) and never asks for the closure. In play, tests, `step`, `verify`, goals runs and every other run, `probe` does one `Option` check and nothing else: the closure is never called and nothing is allocated. A probe is not an event, is never hashed and never recorded in a replay. A probe must be a pure read: capture shared references only, and read no interior-mutable or global state. Rule 5 catches a probe that changes hashed state or events; one that changes only unhashed state, or reads a `Cell` or a static, can give wrong or unrepeatable answers, and that is the game's bug.
10. Probes are observed only on ticks in `from..=to` and handed to the questions after each step, never stored beyond the answer. Per tick and per question, at most the first 1,024 matching probes are kept; the rest are counted in the result's `dropped` and their closures are not called when no other filter wants them. A value over the size cap (rule 18) is replaced as rule 18 says. A game run inside a shell (`TickCtx::at_seed_tick`) is the game itself, so the shell carries the probe log in as it carries the profiler.

### Questions

Each question is an object with an optional `name` (1 to 64 characters; default `q<index>`, names unique within the call) and exactly one of the kinds below. A *condition* is a replay-query condition, `<pointer> <op> <json>` as `game::query::Condition::parse` reads it (`"/alive == true"`, `"/score/0 >= 3"`). A *span* is a closed tick range `{"from": a, "to": b, "ticks": b - a + 1}`, found only within `from..=to`: a span cannot start before `from` (its anchor is at or after it) and one still going at `to` ends there.

11. `{"changed": "<pointer>"}`: every tick `t` in range, `t >= 1`, where the value at the pointer differs from its value at `t - 1`. A match is `{"tick", "before", "after"}`; a missing value reads as `null`, so appearing and disappearing count as changes.
12. `{"stuck": {"pointer", "seconds" | "ticks", "within", "while"}}`: spans where the value at the pointer stayed put. Exactly one of `seconds` (1 to 3600, converted to `seconds * TICK_RATE` ticks) and `ticks` (1 to 10,000,000) gives the duration `d`. A span starts at an anchor tick and goes on while each later tick's value is near the anchor's value. Near means equal, or with `within` (a non-negative integer, default 0; leaf differences computed in `i128`) the same JSON shape with every integer leaf at most `within` from the anchor's and every other leaf equal. A tick that is not near ends the span and anchors the next one. A tick where the value is missing, or where the optional `while` condition does not hold, belongs to no span. A span is reported when `ticks > d`, that is when the value stayed put for at least `d` tick steps. A match is a span plus `"value"`, the anchor's value.
13. `{"when": "<condition>", "for_ticks": n}`: spans where the condition holds for at least `n` ticks (`n` 1 to 10,000,000, default 1).
14. `{"events": {"kind", "id", "value"}}`: every event in range whose kind equals `kind` and, when given, whose `id` and `value` are equal. A match is `{"tick", "kind", "id", "value"}`.
15. `{"probes": {"kind", "id"}}`: every probe in range whose kind equals `kind` (every kind when `kind` is left out, which is how an agent finds out what a game probes) and, when given, whose id is equal. A match is `{"tick", "kind", "id", "value"}`, `value` being the probe's JSON.
16. `{"values": {"pointers": [...], "at": [...]}}`: the state at chosen ticks. `pointers` has 1 to 16 entries, `at` 1 to 64 ticks, each in range and listed in increasing order without repeats. A match is `{"tick", "values": {"<pointer>": value | null}}`, one per tick in `at`.
17. An ordered comparison on a value that is not an integer (rule of `Condition::eval`) is `bad_inputs` naming the question and the state tick where it happened.

### The answer

18. `{"response": "queried", "game", "ticks", "tick_rate", "from", "to", "results": [...], "summary"}`. `ticks` is the replay's length. `results` has one entry per question, in order: `{"name", "kind", "count", "truncated", "matches"}`, plus `"dropped"` for `probes`. `count` (a `u64`) is how many matches there were and `matches` lists the first ones in tick order: at most 10,000 per question, and at most 1,048,576 bytes divided (integer division) by the number of questions per question, counting the sum of each listed match's compact JSON length (`serde_json::to_vec(match).len()`); the first match that does not fit ends that question's list. Any JSON value inside a match (a `before`, `after`, anchor `value`, probe value or `values` entry) whose compact JSON is over 4,096 bytes is replaced by the string `"too large (<n> bytes)"`, so a match is small and memory stays bounded. `truncated` is true when some matches were left out. An answer is only ever given for a replay that matched its recording at every walked tick (rule 5).
19. `summary` is plain text, one line per question in order, starting with its name: `"<name>: <count> <noun>"`, then for spans the longest (`, longest 412 ticks (6.9 s) at 1200..1611`) and for ticked matches the first and last ticks (`, ticks 45..590`), both over all matches, listed or not. A count of 0 has no suffix. The nouns, singular for a count of 1: `changed` change/changes, `stuck` and `when` span/spans, `events` event/events, `probes` probe/probes, `values` tick/ticks. The longest span is the earliest among equals. Seconds are ticks over `TICK_RATE`, written with one decimal. Over MCP the summary is the tool result's text. Each step that adds a kind adds its summary line.

## Conformance tests

Each names the rules it checks; the step that implements a rule adds its tests.

1. `query_changed`: on a Pong replay with no restart, `changed /scores` ticks are exactly the ticks of its `score` events, with `before` and `after` as `state` reads them at `t - 1` and `t`; a run through a win and its restart also reports the reset to `[0, 0]`, which has no event (6, 11).
2. `query_stuck`: a paddle held up reaches the top and is reported stuck from that tick to the end, with the anchor value; a 1-tick wiggle ends a span when `within` is 0 and not when it is wide enough; a span of exactly `d` ticks is not reported and one of `d + 1` is (12).
3. `query_stuck_while`: ticks where `while` fails split spans and belong to none; a missing pointer does the same; a `/@input` condition reads the inputs (7, 12).
4. `query_when`: `when` spans equal `game::query::spans` for the same condition, filtered by `for_ticks` (13).
5. `query_events`: kind, id and value filters (14).
6. `query_values`: values at chosen ticks equal `load` at that tick followed by `state` (6, 7, 16).
7. `query_probes` (RQ-4a part: `probe_log`, on `Session` directly): a test game probes every tick under two kinds; probes arrive at the tick rule 6 gives, with their values; a kindless question lists both kinds; only asked kinds run their closures; a plain `step` never calls a closure; a probe inside a shell's tick is reported (8, 9, 15).
8. `query_probe_limits`: the per-question 1,024 cap with `dropped`, a busy kind not crowding out another, the 4,096-byte replacement, and no probes outside `from..=to` (10).
9. `query_diverged`: a replay with recorded hash index 312 changed answers `replay` naming state tick 313 (while `verify` says 312), another with one event changed names its tick and `events`, and neither answers anything (4, 5).
10. `query_probe_mutates`: a test game whose probe closure changes its state is caught by rule 5 (5, 9).
11. Validation, one file per step: every malformed shape is refused with its field path (1, 3, 7, 11 to 17).
    - `query_validation.rs` (RQ-2a, on `check_questions`): no questions, 33, an unknown field, no kind, a bad or duplicate name, a root or malformed pointer in `changed`.
    - `query_validation_run.rs` (RQ-2b, through the command): `from > to`, `to` past the end, a state range over 1,000,000 ticks is `limit`, and the order of checks (rule 3).
    - `query_validation_stuck.rs` (RQ-2c): two kinds at once, `seconds` and `ticks` together or neither, out-of-range values, a bad `while`, and an ordered comparison on a string failing with its state tick.
    - `query_validation_more.rs` (RQ-3): `when`, `for_ticks`, `events`, unsorted or out-of-range `at`, too many pointers.
    - `query_validation_probes.rs` (RQ-4b): `probes` fields.
12. `query_range`: `from` and `to` bound every kind's matches; a span starts no earlier than `from` and ends at `to`; `changed` at `from` compares with `from - 1` (1, 7, 12, 13).
13. `query_truncated`: 10,001 matches give 10,000, `truncated: true` and `count` 10,001; a question's list stops at its share of the 1 MiB budget; a value over 4,096 bytes is replaced; the summary's first and last ticks cover unlisted matches (18, 19).
14. `query_progress_cancel`: progress every 1,000 ticks and a cancel answering `cancelled` (4).
15. `query_summary`: the summary's lines for each kind (19).
16. `query_front_ends`: the MCP server lists `query`; the guide's `query` example gives the same answer through the library, the REPL and MCP (`front_end_parity`) (1, 18).
17. `walk_replay_verify`: the walker visits every tick in order and stops at the first hash or event divergence, by input index; `verify` answers as before on top of it; the walked session keeps no recording (4).

## Steps

- RQ-0: this contract.
- RQ-1: the shared walker; `verify` moves onto it (test 17).
- RQ-2a: the question types and their checks, as `agent::query::check_questions` (`query_validation.rs`).
- RQ-2b: the `query` command, response and MCP tool, the driver, `changed`, divergence, the budget and its summary line (tests 1, 9, 13, 14, `query_validation_run.rs`).
- RQ-2c: `stuck`, with `within`, `while` and `/@input` (tests 2, 3, `query_validation_stuck.rs`).
- RQ-3: `when`, `events`, `values`, `from` and `to` across kinds, the summary lines (tests 4, 5, 6, 12, 15, `query_validation_more.rs`).
- RQ-4a: probes in the game crate: `ProbeLog`, `TickCtx::probe`, the shell carrying the log, `Session::step_probed` (`probe_log.rs`).
- RQ-4b: `DynSession::step_probed`, `walk_replay_probed` and the `probes` question with its limits (tests 7, 8, 10, `query_validation_probes.rs`).
- RQ-5: the guide, the MCP tool and its instructions, and a Lantern wanderer probe as the worked example (test 16).

## Not in this contract

Queries across many replays at once (`linterna goals query` already runs one condition over a report's kept replays), queries on a live session, derived expressions (sums, distances between two pointers), and writing query results to files.
