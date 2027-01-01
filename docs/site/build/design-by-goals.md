---
title: "Design by goals"
weight: 330
description: "State what play should feel like as numbers in a goals file, then let bots with human skill profiles measure it or tune config values toward it: Bot, profiles, linterna goals evaluate, tune, reproduce and query, reports, remote hosts and limits."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers design by goals. You say what play should feel like as numbers ("a novice takes between 2 and 4 of the opponent's 7 points", "an expert wins most matches"), and the engine plays your game headlessly by the thousand with bots, each made human by a skill profile, and reports whether the goals are met. It can also search the config values you name for ones that meet them. Everything that decides a number is integer arithmetic, so a report reproduces exactly on another machine.

The pieces are a bot (a competent player of your game, written once), a goals file (the targets, in JSON), and the `linterna goals` command, which turns them into a report folder. `crates/pong/pong.goals.json` and `crates/lantern/lantern.goals.json` are worked examples in the engine, and `docs/goals-format.md` in the engine repository lists every field.

## Write a bot

A goal bot plays one slot of your game from the state it sees. The engine supplies the skill levels: you write the player as if it were perfect. Implement `Bot<G>` (in the prelude, with `Intent`, when the `goals` feature is on, which it is by default):

```rust,fragment
use linterna::prelude::*;

/// Walks right until it arrives.
struct Walker;

impl Bot<StepGame> for Walker {
    fn start(_config: &StepConfig, _state: &Steps, _slot: u8) -> Walker {
        Walker
    }

    /// The state before this tick, the tick number and the bot's own random stream.
    fn intent(&mut self, state: &Steps, _tick: u32, _rng: &mut Rng) -> Intent {
        let mut intent = Intent::default();
        intent.player.axis[0] = if state.x < state.goal { 1 } else { 0 };
        intent
    }
}
```

`start(config, state, slot)` makes a fresh bot for each run, given the run's config, its first state and the player slot it plays (0 to 3). `intent` returns an `Intent`: a `PlayerInput` (`axis` and `buttons`) an optional `aim`, as a player's input would be, and a `crank`. A bot must follow the same determinism rules as a game tick: no floats, clocks, threads or hash-map order, and randomness only from the `rng` it is given.

For a [handheld with a crank](../platforms/one-bit-handhelds.md) (`Game::CRANK`) a bot works every input such a game can read: the direction pad is `axis`, A is `buttons::ACTION`, B is `buttons::SECONDARY`, the menu button is `buttons::START`, and `intent.crank` is one of:

| `CrankIntent` | What it does |
| --- | --- |
| `Turn(by)` | Turns by this much each tick, in hundredths of a degree, clockwise positive. `Turn(0)`, the default, leaves the handle alone. |
| `Point { angle, speed }` | Turns the handle to an angle the shorter way, at most `speed` each tick, and keeps it there. 0 is straight up. |
| `Dock` | Folds the handle away. Any other intent folds it out again. |

The run keeps the handle, so `Inputs::crank` always has an angle and a change that belong together. There is one crank, player one's: slot 0 turns it, and the crank of any other slot is ignored. A game without `Game::CRANK` never gets one.

Register the bot by name with `goals::runner::<MyGame, MyBot>("my-bot", "what it does")`. In the engine's own app the call goes beside the game's registration. For a game in its own repository, add it to the catalog your command line is built from (see [A game in its own repository](own-repository.md)):

```rust,fragment
use app::Catalog;
use linterna::goals::runner;

let catalog = Catalog::new()
    .game::<StepGame>(include_str!("steps.json"), "Walk to the goal")
    .bot(runner::<StepGame, Walker>("walker", "walks right until it arrives"))?;
// hand `catalog` to app::tool::main, as for the other commands
```

`Catalog::bot` adds the bot to the game added last, and refuses a runner made for another game. Check a new bot first with the `perfect` profile: it should rarely fail, or every number after that is about the bot and not the game.

## Write a goals file

A goals file is named `<name>.goals.json` and holds one game and one bot type. Here is Pong's, `crates/pong/pong.goals.json`:

```json
{
  "version": 1,
  "game": "pong",
  "seed": 20261217,
  "players": [{ "slot": 0, "bot": "pong-tracker" }],
  "profiles": { "novice": "novice", "expert": "expert", "one_handed": "one_handed" },
  "run": { "stops": [{ "event": { "kind": "win" } }], "max_seconds": 600 },
  "metrics": {
    "player_points": { "final": "/scores/0" },
    "winner": { "category": { "event": "win", "field": "id", "names": { "player": 0, "bot": 1 } } },
    "player_returns": { "count": { "kind": "paddle_hit", "id": 0 } },
    "rally_points": { "progress": "/serves" }
  },
  "goals": [
    { "name": "a novice takes 2 to 4 points of the bot's 7", "profile": "novice",
      "metric": "player_points", "stat": { "percentile": 50 }, "target": { "between": [2, 4] }, "unit": "count" },
    { "name": "an expert wins most matches", "profile": "expert", "metric": "winner",
      "stat": { "rate": { "is": "player" } }, "target": { "at_least": 600 }, "unit": "per_mille" },
    { "name": "a one-handed player returns the ball at least 6 times a match", "profile": "one_handed",
      "metric": "player_returns", "stat": { "percentile": 50 }, "target": { "at_least": 6 }, "unit": "count" }
  ],
  "params": [
    { "pointer": "/bot_reaction_ticks", "kind": "int", "min": "0", "max": "30", "step": "1" },
    { "pointer": "/bot_speed", "kind": "fx", "encoding": "decimal", "min": "0.5", "max": "16", "step": "0.5" }
  ],
  "budget": { "runs_per_eval": 200, "max_runs": 20000 }
}
```

The parts, in the order they matter:

- `game`, `seed` and `players`: the game's `NAME`, a seed that with the run index fixes each run's game and bot seeds (so every profile and every candidate meets the same runs), and the bot slots. `players` lists one to four `{ "slot", "bot", "profile" }`; every slot of one file names the same bot, slots no bot plays are idle, and a slot without `profile` plays whichever profile the goal being measured names. `config` (optional) is the base config, and the game's default when absent.
- `profiles`: the skill levels to measure, by name (below).
- `run`: how a run ends. It stops at the first matching entry of `stops` (an `event` of a given kind, a `condition` on the state such as `"/x >= 1000"` checked every `check_every` ticks, or `"run_end"` for `Game::run_end`), and at the latest after `max_seconds` (1 to 7200).
- `metrics`: what is measured, one integer or nothing per run: `time_to` a stop, `count` of an event, `final` value at a state pointer, `stopped_by`, a `category` of an event's last id or value with names, or a `progress` value for difficulty curves (at most one per file).
- `goals`: each names a profile and a metric, a `stat` (a `percentile` from 1 to 99, a `mean`, or a `rate` of a predicate such as `reached`, `at_least`, `at_most`, `equals` or `is`), a `target` (`between`, `at_most` or `at_least`) and a `unit` (`per_mille` for every rate, `ticks` or `seconds` for a time, `count` or `raw` otherwise). An optional `weight` scales a goal's share of a candidate's loss in a tune.
- `params` and `budget`: what a tune may change and how much work it may do. A file that is only evaluated needs neither. `budget.runs_per_eval` (16 to 1,000,000, default 200) is the runs per profile in one evaluation.
- `report` (optional): heat maps of where events happened, binned into square cells.

Unknown fields are errors everywhere, and loading lists every problem at once, each naming its field (such as `goals[2].unit`). A goal that names a profile no slot can play is refused.

## Skill profiles

A profile makes the bot human by delaying and degrading what it decides. It changes when the bot's intents take effect, not what the bot sees: the bot reads the present state and its input lands its reaction time later. A profile is a preset's name, an object of fields over a preset, or every field with no preset:

```json
"profiles": {
  "novice": "novice",
  "steady": { "preset": "average", "reaction_ms": [180, 240] }
}
```

The fields are `reaction_ms` (`[low, high]`, drawn once per run and applied to everything), `hesitation_ms` (extra delay before each change), `min_hold_ms` (an input stays at least this long), `aim_error_deg` (each new direction, aim and place the crank points to is turned by up to this much), `press_miss_per_mille` (the chance a new button press is missed) and `hands` (`"both"`, or one hand, which reaches only the buttons in a mask and, with `axis`, the stick and the crank). The presets are:

| Preset | Reaction (ms) | Hesitation (ms) | Hold (ms) | Aim error (deg) | Missed presses (per 1000) | Hands |
|---|---|---|---|---|---|---|
| `perfect` | 0 to 0 | 0 | 0 | 0 | 0 | both |
| `expert` | 150 to 200 | 40 | 50 | 2 | 5 | both |
| `average` | 200 to 280 | 100 | 80 | 5 | 20 | both |
| `novice` | 250 to 400 | 250 | 120 | 10 | 50 | both |
| `slow` | 400 to 700 | 400 | 250 | 15 | 80 | both |
| `one_handed` | 220 to 320 | 150 | 100 | 8 | 30 | one hand: Action, Start and Back with the stick, one at a time |

The preset numbers are estimates from published reaction-time and motor-control ranges, not measured players. A released preset never changes: a changed one gets a new name, so old reports stay reproducible. A missed press stays released until the bot releases the button and presses it again, so a bot that holds a button forever never retries a missed press. Write bots that commit early and tolerate lateness, as a person does: a bot that steers by exact positions (turning at a corridor's mouth, stepping off a ledge) acts on a decision that is already stale when it lands.

## Run it

```sh
linterna goals evaluate crates/pong/pong.goals.json
```

```sh
linterna goals tune crates/pong/pong.goals.json
```

```sh
linterna goals reproduce .linterna/goals/pong-0123456789abcdef/report.json
```

```sh
linterna goals query .linterna/goals/pong-0123456789abcdef/report.json "/scores/0 >= 3"
```

- `evaluate FILE` measures the file's base config on `runs_per_eval` runs per profile and writes a report. Options: `--runs N` (1 to 1,000,000, instead of the file's value), `--set /pointer=json` (try a change to the base config, repeatable), `--out FOLDER` and `--jobs N`.
- `tune FILE` searches the file's `params` toward its goals within `budget.max_runs`, then confirms its choice on held-out runs it never searched on. It never changes your config: the report names the values it chose, and applying them is your call. A tune stops when every goal is met (`all_met`), when no step is left to try (`converged`) or when the next evaluation would pass the budget (`budget`). Options: `--out` and `--jobs`.
- `reproduce REPORT` re-runs a report's evaluations and checks every run record and digest against the report. It prints `reproduced: N evaluations match their records and digests`, or fails naming the first run that differs.
- `query REPORT CONDITION` runs a condition over the report's kept replays, `<pointer> <op> <json>` such as `/scores/0 >= 3`, and prints one JSON line per replay with the first tick it holds (or null) and how many ticks it holds. The same conditions are described in [Asking questions of a replay](replay-queries.md).

`--jobs` is the number of runs in parallel and defaults to all cores but one. `--bench` with `evaluate` times the evaluation on one job and on `--jobs` and prints runs and ticks per second and the parallel efficiency. The commands print progress on stderr and the report's path as the last line of stdout. A game with no registered bot for the file's `bot` is an error that lists the bots it has.

## Read the report

Each run writes a folder, `.linterna/goals/<name>-<digest>/` by default (`--out` chooses another), named by the file and the report's digest, so the same work writes the same folder, and a folder that holds a different report is refused until you pass `--out` for it. It holds:

- `report.json`: everything, for tools. `report.md`: the same for people.
- `replays/`: the runs that tell most (failures, the fastest and slowest, the one nearest the median), at most 64, watchable with `linterna play <game> --replay <file>`.
- `curve-<metric>.csv`, `curve-<metric>-stops.csv` and `curve-<metric>.svg`: how far each profile gets, for the `progress` metric.
- `heat-<name>.json` and `heat-<name>.png` for each heat map the file asks for, where the game gives event positions.

A goal is met when its whole interval (about 95 percent confidence) lies inside the target, missed when it lies wholly outside, and uncertain otherwise, including with fewer than 16 runs. Raise `runs_per_eval` rather than read an uncertain estimate. A rate is reported per thousand runs and a time as a tick count or seconds as the goal's unit says. A percentile whose rank falls among runs that never reached the stop reads "not reached". The report's warnings and the provenance (engine and game commits, whether each tree was clean, the lock file's hash, the compiler) say what code made it.

## Budgets, held-out runs and limits

- A tune's budget counts every run it makes. Each evaluation costs its new runs times the number of profiles the goals name (`P`), and the tune reserves `2 * (2 * runs_per_eval * P)` for the held-out confirmation, so `max_runs` must be at least `runs_per_eval * P + 4 * runs_per_eval * P`. `runs_per_eval` is limited to 500,000 in a file with parameters, since the held-out evaluation runs twice as many.
- A file tunes at most 16 parameters. A parameter is `{ "pointer", "kind": "int" or "fx", "encoding", "min", "max", "step" }` with decimal text for the numbers, at most 4,096 grid values and 9 decimal places, and its pointer must exist in the base config. An `fx` parameter names the encoding the game's config uses for that value: `decimal` (text such as `"1.25"`) or `raw` (the raw `Fx` integer, the value times 65536).
- Profile, metric and heat map names become file names, so each is 1 to 64 characters with no `/`, `\` or control character and must not start with a dot.
- A goal that is still missed after a tune is an answer, not a failure of the tool: it says that no value of the parameters the file lets the tuner change meets it.
## Remote hosts

`--remote hosts.json` (a flag of `linterna goals`, with `evaluate` or `tune` only) spreads the runs over your own machines through `ssh`:

```sh
linterna goals --remote hosts.json evaluate crates/pong/pong.goals.json
```

```json
{ "hosts": [
  { "name": "builder", "destination": "me@builder.local", "jobs": 14, "timeout_seconds": 1800,
    "dir": "~/code/game-engine", "command": "cargo run --release --locked -p app --bin linterna --" }
] }
```

The work is split into contiguous shards weighted by `jobs`. Before sending one, the coordinator checks on the host that its checkout is at the same commit as this checkout, with a clean tree, and refuses the host otherwise; this checkout must itself be at a known commit with a clean tree, or no host is used. Each host runs `cd <dir> && <command> goals worker --jobs <jobs>`, so cargo builds exactly that commit there; for a game in its own repository `command` is its xtask. A host that is refused, fails or passes its `timeout_seconds` has its shard run locally, with a warning on stderr. A sample of every returned shard is re-run locally and a difference stops the work with an error naming the host, so a report made with hosts has the same digest as one made without.

A shared machine, such as a build server, can take goal runs only while it is otherwise idle. Give it an idle probe in `idle_probes`, by host name beside `hosts`: a command run there before each batch that exits 0 only when the machine is free. A busy host's share runs locally. The worker reads its shard from standard input, and treats that stream closing before it is done as its coordinator giving up (it exits with status 3), so the host's command and any wrapper must pass standard input through.

## From an agent

The agent command line has the same as its `goals` command (see [The agent interface](../agent/overview.md)): `action` is `evaluate` or `tune`, and the file is given as `path` inside the root or inline as `goals`. It writes the same folder, answers with the report's path, each goal's result (and `before` for a tune), why a tune stopped, the kept replays (which can be loaded at the tick that shows the moment) and the warnings. A call may spend at most 20,000 runs, the held-out reserve of a tune included; the command line takes larger budgets.

## Limits

- A bot sees the present state and its input lands later. That keeps bots simple, but a bot that is exact only at the instant it decides will look worse at slow reaction times than a person would. The goals measure the bot as much as the game.
- Goals measure what the bot can do. A game that bots cannot play well cannot be measured well, and the `perfect` profile is the check.
- Only the engine's Pong, Lantern and the 3D arena preview ship bots at this version. Any other game needs its own `Bot` and a registered runner.
- A heat map that asks for `over_capture` is drawn over a capture only by the command line. The engine's library writes the plain map and says so.
