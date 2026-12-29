---
title: "Watching and replaying a run"
weight: 20
description: "What a replay file holds, how to record one (linterna play --record, game-run, the F9 bug report, Session::record), how to watch it in a window with linterna play --replay, and how to verify it with linterna game-verify."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers replays: what is in a replay file, the ways to record one, how to watch one in a window, and how to check that one still reproduces. It relies on the [determinism rules](determinism.md): a run is a pure function of its config, seed and inputs, so a short file is enough to reproduce it exactly.

## What a replay holds

A replay is one JSON file. It holds the inputs the game was given, not the states it went through, and the hash it reached after every tick, so replaying it means running the game again from tick 0. This is the whole file for a one tick run of Pong (the config is stored in full, defaults included):

```json
{"version":1,"game":"pong","config":{"ball_speed":"12","ball_speed_max":"26","ball_speed_step":"0.75","bot_reaction_ticks":8,"bot_speed":"9","p1":"human","p2":"bot","paddle_speed":"16","serve_delay_ticks":45,"win_score":7},"seed":1,"inputs":[{"players":[{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0}]}],"hashes":["36f6f3e9bb809521"],"events":[[]]}
```

- `version` is 1, 2 when the session had a launch context (see [Determinism](determinism.md#what-the-engine-checks)), or 3 when it ran with content packs (see [Mods and content packs](../build/mods-and-content-packs.md)). Any other version is refused.
- `game` is the game's `Game::NAME`. A replay is only accepted by the game it names.
- `config` is the full config JSON the game started from, and `seed` is the session seed.
- `inputs` has one entry per tick: `players` (four entries, each with an `axis` of `[x, y]`, every value -1, 0 or 1, and a `buttons` bitset), plus `mouse`, `aim`, `ui`, `motion`, `fingers`, `face` and `crank` when the tick had them. Axes are clamped to -1 to 1 before they are recorded.
- `hashes` has the state hash after each tick, as 16 hex digits.
- `events` has, for each tick, the events the game emitted with `ctx.emit` (`kind`, `id` and `value`). `event_positions` (positions for presentation), `launch` and `content` (the packs the run used, in load order, in a version 3 replay) appear only when there are some. A tick of an online match (see [Online play](../build/online-play.md)) also carries a `net` field in its `inputs` entry.

The three lists always have the same length, the number of ticks. Written compactly, as `play --record` and F9 do, a tick takes about 145 bytes, so an hour at 60 ticks a second is about 30 MB; `game-run --record` writes the file indented, which is about three and a half times larger.

A replay stays valid only as long as the game's rules do. After you change gameplay, old replays stop verifying at the first tick the change touches, and there is no migration: record new ones.

## Record a run

- **Record live play on window close.** Run `linterna play pong --record run.json` and close the window with its close button, or with Escape in a game where Escape quits. On a Mac, Cmd+Q ends the program before the file is written. The file holds the current run up to the tick you close on, including when the rewind bar is open. A config reload starts a fresh run. Use this option for live play without `--shell` or `--replay`.
- **In the window, press F9.** It saves a bug report: a folder named `<game>-t<tick>` (with `-2`, `-3` and so on if that name is taken) inside `bug-reports/` in the folder the game was started from, holding `replay.json` (every input played so far), `state.json` (the state now), `bundle.json` (the replay, the tick, the state hash there, the game's `Game::VERSION` and the engine version; `no-bundle.txt` says why instead for a session whose state was edited, such as a loaded save), `screenshot.png` (left out, with a message in the terminal, when there is no GPU) and a `README.txt` that says how to watch, check and test it. Set `Game::VERSION` to `env!("CARGO_PKG_VERSION")` so reports name the build. Anyone can watch the replay to see exactly what happened, and a test can load it to check a fix. `linterna::play::<MyGame>(config).bug_reports(None)` turns the key off. A game that was continued from a save has no replay from its first tick, so its report has the state and the screenshot but no replay, and its README says why. To turn a report into a failing regression test, see [From bug report to failing test](../build/bug-report-to-test.md) (`cargo xtask repro`).
- **From a test,** call `session.record()` (see [Test it](../build/testing.md)).
- **From the command line,** `game-run` plays a game headlessly for a number of ticks, with every player idle, and writes the replay. That is useful for games with bots (set a bot with `--set`, as in the second command below), and it prints the game, the tick and the hash. A `GameReplay` implements `serde::Serialize` and `Deserialize`, so a test can write one with `serde_json::to_string_pretty(&replay)`, and `linterna::game::replay::load_game_replay(&text)` reads it back:

```sh run
cargo run -p app --bin linterna -- game-run pong --ticks 600 --record run.json
cargo run -p app --bin linterna -- game-run pong --ticks 600 --set '/p1="bot"' --record bots.json
cargo run -p app --bin linterna -- game-verify run.json
```

- **From an agent,** the `save` command writes a session's replay (see [Agent interface](../agent/overview.md)).

## Share and question a run

Two more ways to use a recording. A moment link opens the web build paused at an exact tick of a recorded run (see [Moments and rewind](../build/moments-and-rewind.md), which also covers the F6 rewind in debug builds). A saved replay can answer questions without anyone watching it, such as where the player was stuck or every tick a value changed (see [Replay queries](../build/replay-queries.md)).

## Watch a run

```sh
cargo run -p app --bin linterna -- play pong --replay run.json --speed 2
```

This opens a window, runs the game from the replay's config and seed, and feeds it the recorded inputs, with sound unless you add `--mute`. `--speed` is a whole number of recorded ticks per real-time tick (default 1). When the recording ends the window stays open on the last frame. Watching writes no saves and no profile.

`play <game> --config file.json` (without `--replay`) also reloads the config file when it changes and restarts the game on the new numbers.

## Verify a run

```sh
cargo run -p app --bin linterna -- game-verify run.json
```

It re-runs the replay from tick 0 and checks the hash and then the events after every tick. It prints `{"ok":true}` when all of them match. Otherwise it prints `{"ok":false,"tick":N,"what":"hash"}` (or `"events"`) with the first tick (counting from 0) that differs, says `replay diverged` and exits with an error, so it works as a check in a script. It also refuses a replay whose game is not registered, whose version it does not know, or whose three lists differ in length. From Rust, `linterna::game::replay::verify::<MyGame>(&replay)` does the same and returns `Ok(None)` for a clean run.

## Your own game and these commands

`game-run`, `game-verify` and `play` take the name of a game in the engine's catalog, listed in `crates/app/src/registry.rs`: `pong`, `lantern` and a few samples and fixtures. They are the engine's own games. A game made with `cargo xtask new` is not in that list: to use the commands on it, add one `game::<MyGame>(config, description)` line to the `GAMES` table in `crates/app/src/registry.rs`, and the crate as a dependency of `crates/app`. The first argument is the config as JSON text, normally `include_str!("<path to my_game.json>")` (an absolute path when the game lives outside the engine checkout), and the second is a one-line description. Do not add `.preview()`: a previewed game is hidden from the plain `games` list and shown only with `--previews`. A game in its own repository builds its own catalog and runs the same commands with `cargo xtask` in place of `cargo run -p app --bin linterna --`. Without that, F9 in the game's window still saves a bug report and `verify::<MyGame>` in a test still works, but the report's README names `linterna play` commands that will not find the game.
