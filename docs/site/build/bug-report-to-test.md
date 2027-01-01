---
title: "From a bug report to a failing test"
weight: 380
description: "Press F9 to save a bug report, turn its bundle.json into a regression test with cargo xtask repro (optionally with --expect), do the same with the agent repro command, and use linterna::repro in code."
engine_version: "%%ENGINE_VERSION%%"
---

This page follows a bug from the moment a player sees it to a test that fails until it is fixed. Because a run is a pure function of its config, seed and inputs, a replay reproduces the bug exactly, and a test can load it. The pieces are the F9 key that saves a report, `cargo xtask repro` that checks the report and writes the test, the agent `repro` command that does the same in one call, and `linterna::repro` that the generated test calls.

## Saving a report

Press F9 while playing. The game writes a folder under `bug-reports/` (in the folder the game was started from) named `<game>-t<tick>`, with `-2`, `-3` and so on when the name is taken:

| File | What it holds |
|---|---|
| `replay.json` | The run's replay from tick 0. |
| `state.json` | The game state at the moment of the report. |
| `screenshot.png` | What was on screen, when a screenshot could be taken (a machine with no GPU leaves it out and says so). |
| `README.txt` | How to watch, check and test the report. |
| `bundle.json` | The bundle `repro` reads (below). |

`linterna::play(config).bug_reports(None)` turns the key off, and `bug_reports(Some(dir))` moves the folder. The report is of the tick the game was at when F9 was pressed (after a rewind, the tick on screen; see [Moment links, rewind and branch](moments-and-rewind.md)).

`bundle.json` is the replay plus what is needed to check and name it: the format `version` (1), the `game`, the `game_version` (what `Game::VERSION` says; set it to `env!("CARGO_PKG_VERSION")`, as it is empty by default), the `engine_version`, the `tick` F9 was pressed at, the state `hash` there, an optional `note` you can fill in by hand, and the `replay`. A session that was resumed from a save has no replay from tick 0, and one whose state was edited (a loaded save, `with_state`) has a replay that does not reach the reported state. Such a folder holds `no-bundle.txt` saying why, instead of `bundle.json`, and `repro` refuses it.

## Making the test

One command checks that the report reproduces bit for bit on your current build and writes a regression test from it:

```sh
cargo xtask repro bug-reports/dodge-t812 --package samples
```

The first argument is the report folder or its `bundle.json`, relative to the repository root unless absolute. A report folder from before bundles (only `replay.json`) or any saved replay works too, as a report at its last tick. The command runs the package's binary (the one named like the game, else like the package; pick another with `--bin`) without opening a window, so that binary has to play through `linterna::Play::run`, and the game's package must be built with the `window` feature. If the binary exits without writing a test, the command fails and says so.

It writes two files, never overwriting one (a taken name gets `_2`, `_3`, ...):

- `crates/samples/tests/bug_dodge_t812.rs`, the test.
- `crates/samples/tests/data/bug_dodge_t812.json`, the bundle it loads.

A crate whose tests are merged into `tests/suite/main.rs` gets the new module added there. If the report no longer reproduces, the command names the first tick whose state differs and writes nothing.

Without `--expect`, the test has two parts. `dodge_t812_reproduces` pins the state hash the report recorded; it changes when the game's behavior does, so delete or re-pin it with the fix. `dodge_t812_expected_behavior` fails until you replace its failure with what should have happened at that tick (the failure message prints the state there).

## Saying what should have happened

Better, say it up front, as a replay query: a JSON pointer into the state, an operator (`==`, `!=`, `<`, `<=`, `>` or `>=`) and a JSON value. Ordered comparisons take integers.

```sh
cargo xtask repro bug-reports/dodge-t812 --package samples --expect "/alive == true"
```

The test is then one check, `dodge_t812_meets_expectation`, that asserts the query at the report tick. It fails now with the reason (`dodge bug report at tick 812: expected /alive == true, but /alive is false`) and passes once the bug is fixed. The command says whether it fails now, and warns when the query already holds (then the test passes today, so check that it is the behavior the report is about). Run it like any test:

```sh
cargo test -p samples --test samples_tests bug_dodge_t812
```

A query that can never hold at the report tick is refused rather than written as a test that would fail even after the fix: a pointer that is not in the state, or `==` against a value of another JSON type (`/alive == 1` for a boolean).

The test loads the bundle and steps its recorded inputs without comparing the recorded hashes, so it still runs after your fix changes the game. That has a catch: a change to the game before the report tick can steer the run away from the bug, and the test then passes while the bug is still there. When an `--expect` test turns green, watch the report's replay (`linterna play <game> --replay replay.json`) to check that the run still reaches the situation it reported and that your fix is what made the test pass.

Two more things to know about the generated file. It calls the `linterna` facade (`linterna::repro`), so a crate that does not depend on it needs `linterna` as a dev-dependency. And it names the game type by `std::any::type_name`, its defining path, so a game type defined in a private module and re-exported elsewhere, or defined in a binary, needs that line edited.

## The same in one agent call

An agent does the same with the `repro` command of `linterna repl` and `linterna mcp`. It takes `path` (the report folder, its bundle, or a replay a `save` wrote), optional `tests` (the folder to write into, default `tests`, inside the server's root) and optional `expect`:

```json
{"command": "repro", "path": "bug-reports/dodge-t812", "tests": "crates/samples/tests", "expect": "/alive == true"}
```

The answer says whether the report `reproduced`, the tick and hash, `diverged_at` (the first tick that differs, when it did not), the `test` and `data` files it wrote, `fails_now` (whether the `expect` fails now, or `null` without one) and a `message` that tells all of it in words, with `warnings` for version differences between the report and this build. The agent form warns in `message`, rather than failing, when `tests` is not a package's `tests/` folder or the package does not depend on `linterna`. It resolves every path inside the server's root, so a report outside it is a `path` error (see [Errors](../agent/errors.md)), and it only knows the games the program registers, so for a game of your own use `cargo xtask repro`. A full example answer is on [The commands](../agent/commands.md#repro).

## In code

`linterna::repro` re-exports `game::repro` and adds the pieces the command uses:

- `BugBundle` is the bundle: `BugBundle::of(&session, note)` makes one, `BugBundle::read(text)` reads a bundle or a plain replay (a replay becomes a report at its last tick), and `to_json` writes it.
- `reproduce::<G>(&bundle)` re-runs the report and says whether every state matches, or the first tick that does not. `check::<G>(&bundle, expect)` does that and also tells whether an expectation fails now and what differs in versions.
- `state_at::<G>(json)`, `hash_at::<G>(json)` and `expect::<G>(json, "/alive == true")` are what a generated test calls: the state or hash at the report tick, reached without comparing recorded hashes, and the query asserted there. `ReproError` says why one failed, with `Unmet` carrying the message above.

```rust,fragment
use linterna::repro;

const BUNDLE: &str = include_str!("data/bug_dodge_t812.json");

#[test]
fn the_player_is_alive_at_the_report_tick() {
    if let Err(e) = repro::expect::<samples::dodge::Dodge>(BUNDLE, "/alive == true") {
        panic!("{e}");
    }
}
```
