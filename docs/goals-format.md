# The goals file format

A goals file (`<name>.goals.json`) states what play should feel like as numbers, for one game and one bot type. `linterna goals evaluate` measures a config against it and `linterna goals tune` searches the file's parameters for values that meet it. The rules behind every field are in the design-by-goals contract (`docs/superpowers/specs/2026-12-17-design-by-goals-contract.md`); this page is the field reference. The file is JSON, unknown fields are errors everywhere, and loading lists every problem at once, each naming its field (such as `goals[2].unit`).

## Example

This is `crates/goals/tests/data/example.goals.json`, which the `goals` tests resolve:

```json
{
  "version": 1,
  "game": "corridor",
  "seed": 7,
  "players": [{ "slot": 0, "bot": "corridor-runner" }],
  "profiles": {
    "novice": "novice",
    "steady": { "preset": "average", "reaction_ms": [180, 240] }
  },
  "run": {
    "stops": [{ "event": { "kind": "died" } }, { "event": { "kind": "cleared" } }],
    "max_seconds": 60
  },
  "metrics": {
    "clear_time": { "time_to": { "event": { "kind": "cleared" } } },
    "cause": { "category": { "event": "died", "field": "value", "names": { "pit": 1, "spike": 2 } } },
    "reach": { "progress": "/x" }
  },
  "goals": [
    { "name": "novices clear in 20 to 40 seconds", "profile": "novice", "metric": "clear_time",
      "stat": { "percentile": 50 }, "target": { "between": [20, 40] }, "unit": "seconds" },
    { "name": "few novice spike deaths", "profile": "novice", "metric": "cause",
      "stat": { "rate": { "is": "spike" } }, "target": { "at_most": 50 }, "unit": "per_mille" },
    { "name": "steady players clear within 30 seconds", "profile": "steady", "metric": "clear_time",
      "stat": { "rate": { "at_most": 30 } }, "target": { "at_least": 800 }, "unit": "per_mille" }
  ],
  "params": [{ "pointer": "/window", "kind": "int", "min": "4", "max": "36", "step": "1" }],
  "budget": { "runs_per_eval": 64, "max_runs": 20000 },
  "report": { "heat_maps": [{ "name": "deaths", "event": { "kind": "died" }, "cell": "25" }] }
}
```

## Top level

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | integer | Always `1`. A change to the seed streams or any released preset makes a new version. |
| `game` | text | The game's `Game::NAME`. |
| `config` | object, optional | The base config. Absent means the game's default config. |
| `seed` | integer | With a run index, fixes each run's game and bot seeds. Every candidate and profile meets the same runs. |
| `players` | list | The bot slots (below). |
| `profiles` | object | Skill profiles by name (below). Profiles are numbered in name order. |
| `run` | object | How a run ends (below). |
| `metrics` | object | What is measured, by name (below). A run record keeps metrics in name order. |
| `goals` | list | The targets (below), at least one. |
| `params` | list, optional | What the tuner may change (below). Empty or absent for a file that is only evaluated. |
| `budget` | object, optional | How much work an evaluation or a tune does (below). |
| `report` | object, optional | Heat maps (below). |

## Bot slots

`players` lists one to four `{ "slot": 0..3, "bot": "<registered bot name>", "profile": "<profile name>" }`. Every slot of one file names the same bot (a game registers its bots by name). Slots no bot plays are idle. A slot without `profile` plays the profile being measured: when a goal names `novice`, its runs play every such slot as a novice. A slot with `profile` always plays that profile, for an opponent who should not change with the goal, and a goal whose profile no slot can play is refused.

## Profiles

A profile is a preset's name (`"novice"`), or an object of fields over a preset (`{ "preset": "average", "reaction_ms": [180, 240] }`), or every field without a preset:

| Field | Type | Meaning | Limit |
| --- | --- | --- | --- |
| `preset` | text | The preset the other fields change. | a preset name |
| `reaction_ms` | `[low, high]` | A delay drawn once per run, uniformly from this range. The bot acts this late on everything it decides. | low at most high, high at most 2000 |
| `hesitation_ms` | integer | Extra delay before each change, drawn per change from 0 to this. | 5000 |
| `min_hold_ms` | integer | An input stays at least this long before it changes. | 5000 |
| `aim_error_deg` | integer | Each new axis direction, aim and place the crank points to is turned by up to this many degrees (triangular distribution). | 90 |
| `press_miss_per_mille` | integer | Each new press is missed with this chance per 1000; a missed button stays released until the bot releases and presses it again. | 1000 |
| `hands` | `"both"` or `{ "one": { "buttons": mask, "axis": bool, "one_at_a_time": bool } }` | With one hand, only the buttons in the mask and, with `axis`, the stick, aim and crank are reachable; with `one_at_a_time`, a tick carries one of the stick, the buttons and a turning crank. | |

Milliseconds convert to ticks as `ceil(ms * TICK_RATE / 1000)`.

### Presets

The values are estimates from published reaction-time and motor-control ranges (the DG-2b LOG entry names the sources), not measured players. A released preset never changes; a changed one gets a new name, such as `novice-2`, so old reports stay reproducible.

| Preset | Reaction ms | Hesitation ms | Hold ms | Aim error deg | Missed presses per mille | Hands |
| --- | --- | --- | --- | --- | --- | --- |
| `perfect` | 0 to 0 | 0 | 0 | 0 | 0 | both |
| `expert` | 150 to 200 | 40 | 50 | 2 | 5 | both |
| `average` | 200 to 280 | 100 | 80 | 5 | 20 | both |
| `novice` | 250 to 400 | 250 | 120 | 10 | 50 | both |
| `slow` | 400 to 700 | 400 | 250 | 15 | 80 | both |
| `one_handed` | 220 to 320 | 150 | 100 | 8 | 30 | one hand: Action, Start and Back (mask 7) with the stick, one at a time |

## Runs

`run` is `{ "stops": [...], "max_seconds": 1..7200, "check_every": 6 }`. A run ends at the first stop that matches, checked after each tick from tick 1 in list order, and at the latest after `max_seconds` (the tick limit, which is always the last stop). A stop is:

- `{ "event": { "kind": "died", "id": 3, "value": 1 } }`: an event of that kind (and id and value, when given) in the tick.
- `{ "condition": "/x >= 1000" }`: a replay-query condition on the state, checked every `check_every` ticks (so up to `check_every - 1` ticks late; set 1 for exact timing at a cost).
- `"run_end"`: `Game::run_end` returning a summary.

## Metrics

Each metric yields one integer, or nothing, per run:

| Metric | Value |
| --- | --- |
| `{ "time_to": <stop> }` | The tick at which the stop first matches, or "not reached". |
| `{ "count": { "kind": .., "id": .., "value": .. } }` | How many matching events the run had. |
| `{ "final": "/pointer" }` | The integer at the pointer when the run stops; nothing if missing or not an integer. |
| `"stopped_by"` | The index of the stop that ended the run; the tick limit is the last index. |
| `{ "category": { "event": "died", "field": "id" or "value", "names": { "pit": 1 } } }` | The named number of the last matching event; a number not listed is `other:<n>`. |
| `{ "progress": "/pointer" }` | As `final`, and the source of difficulty curves. At most one per file. |

## Goals

A goal is `{ "name", "profile", "metric", "stat", "target", "unit", "weight" }`:

- `stat` is `{ "percentile": 1..99 }`, `"mean"` (not on `time_to` or `category`), or `{ "rate": <predicate> }`.
- A rate's predicate is `"reached"` (a `time_to` metric that happened), `{ "at_least": n }`, `{ "at_most": n }`, `{ "equals": n }` (numeric metrics; on a `time_to` metric `n` is in seconds), or `{ "is": "<name>" }` (a `category` metric).
- `target` is `{ "between": [low, high] }`, `{ "at_most": x }` or `{ "at_least": x }`.
- `unit` says what the target's numbers are: `per_mille` for every rate; `ticks` or `seconds` for a percentile of a `time_to` metric; `count` or `raw` otherwise. Seconds convert to ticks as `seconds * TICK_RATE`.
- `weight` (default 1) scales the goal's share of a candidate's loss.

A goal is Met when its whole confidence interval lies inside the target, Missed when the whole interval lies outside it, and Uncertain otherwise, including with fewer than 16 runs.

## Parameters

A parameter is `{ "pointer": "/window", "kind": "int" or "fx", "encoding": "raw" or "decimal", "min": "4", "max": "36", "step": "1" }`. The numbers are decimal text (`"0.25"`), never JSON numbers. The grid is `min, min + step, .., max` worked out exactly in decimal: `max - min` must be a whole number of steps, with at most 4096 values and at most 9 decimal places. `int` takes integers and no encoding. `fx` needs the encoding the game's config uses for that value: `decimal` writes text with the grid's decimal places (`"1.25"`), `raw` writes the nearest raw `Fx` integer (value times 65536). The pointer must exist in the base config, a file tunes at most 16 parameters, and the tuner changes nothing but these values.

## Budget

`budget` is `{ "runs_per_eval": 200, "max_runs": 20000, "jobs": 8 }`:

- `runs_per_eval` (default 200, 16 to 1,000,000, or to 500,000 in a file with parameters, since a tune's held-out evaluation runs twice as many): runs per profile in a full evaluation.
- `max_runs`: required for a file with parameters. Every evaluation costs its new runs times the number of profiles the goals name (`P`); a tune reserves `2 * (2 * runs_per_eval * P)` for its held-out confirmation, so `max_runs` must be at least `runs_per_eval * P + 4 * runs_per_eval * P`.
- `jobs`: worker threads; the default is the machine's parallelism minus one.

## Report

`report` is `{ "heat_maps": [...] }`. A heat map is `{ "name", "event": <event match>, "pointer": "/pos", "cell": "25", "bounds": [["0", "0"], ["1000", "20"]], "over_capture": false }`: the positions of matching events binned into square cells of `cell` world units (an exact decimal), over `bounds` or the positions' bounding box. Positions come from the event's own position (`TickCtx::emit_at`) or, for an event without one, from `pointer` in the state at that tick (a `serde_pos` position or an `[x, y]` integer pair in whole units). With `over_capture`, the command line draws the grid over a capture of the base config.

Profile, metric and heat map names become file names in the report folder (`replays/<profile>-<run>.json`, `curve-<metric>.csv`, `heat-<name>.png`), so each must be 1 to 64 characters with no `/`, `\` or control character and must not start with `.`.

## Remote hosts

`linterna goals --remote hosts.json evaluate <file>` (or `tune`) runs the work on the owner's machines over `ssh`. The hosts file is JSON:

```text
{ "hosts": [
  { "name": "builder", "destination": "me@builder.local", "jobs": 14, "timeout_seconds": 1800,
    "dir": "~/code/game-engine", "command": "cargo run --release --locked -p app --bin linterna --" }
] }
```

A host may also be given an idle probe in `idle_probes`, by host name, beside `hosts`: `"idle_probes": { "gate": "<command>" }`. The probes run on their hosts (through `ssh`, at most a minute, all at once) before each batch is sent, and a host takes the batch only if its probe exits 0; otherwise its share runs locally and stderr says once that the host was busy. A probe that does not finish in time takes its host out for the rest of the command, so a hung host costs one wait, not one per batch. Goal runs may use the Macs any time and the shared gate server only when its gate queue is empty (the owner's decision), so a gate-server entry runs its command under that machine's `heavy` wrapper and names as its probe a command that exits 0 only when the gate queue is empty (the gate queue's own status command; see the gate server's runbook). `idle_probes` may name only hosts the file lists. The worker reads its shard from stdin and treats stdin closing before it is done as its coordinator giving up: it says so on stderr and exits with status 3. So the host's `command`, and any wrapper it runs under, must pass the coordinator's stdin through (not `ssh -n`, nor a wrapper that detaches or closes stdin), or every shard stops at once and runs locally.

The work is split into contiguous shards weighted by `jobs`. Before sending a shard the coordinator runs `git -C <dir> rev-parse HEAD` and `git -C <dir> status --porcelain` on the host and refuses it unless it is at this checkout's commit with a clean tree; this checkout must itself be at a known commit with a clean tree, or no host is used. Each host runs `cd <dir> && <command> goals worker --jobs <jobs>`, so cargo builds exactly that commit there; for a game in its own repository `command` is its xtask. A host that is refused, fails or passes its `timeout_seconds` (default 1800; `jobs` and `timeout_seconds` must be at least 1) has its shard run locally, with a warning on stderr; the checkout checks get at most a minute each, and a worker still running 5 seconds after its last record is stopped. A sample of every returned shard is re-run locally, and a difference stops the work with an error naming the host, so a report made with hosts has the same digest as one made without.
