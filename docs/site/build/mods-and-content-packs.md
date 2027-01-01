---
title: "Mods and content packs"
weight: 350
description: "Let players change your game with data: content packs (a folder or one .lpak file with a manifest), the ContentSet a game reads, and sandboxed WebAssembly mods with fuel limits and a declared API. Includes what is not wired yet."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers content packs and mods. A content pack is a folder of files (tuning data, art, text) with a manifest, loaded in a fixed order and checked against limits. A mod is a small WebAssembly module inside a pack that the game calls at hooks you choose, in a sandbox that cannot run for long, cannot see anything you did not declare and cannot break determinism. Both are part of the replay: a replay or a save records which packs it was made with, and refuses to play without the same ones.

At %%ENGINE_VERSION%% the library side is complete and a game can use it, but no host loads packs yet (see [Known gaps](#known-gaps)). The `content` crate and the game's `Session` APIs are in the engine, and the facade exposes them as `linterna::game::content`. The mods crate is behind the `mods` feature of `linterna`, which is off by default.

## What a pack is

A pack is a folder with a `pack.json` at its root, or the same folder packed into a single `.lpak` file. The manifest names it and says what it needs:

```json
{
  "format": 1,
  "id": "dodge-tougher",
  "version": "1.0.0",
  "game": "dodge",
  "title": "Dodge, tougher",
  "description": "Faster chasers that come more often, and a flanker mod.",
  "authors": ["Linterna samples"],
  "license": "MIT",
  "requires": [],
  "mods": [{ "name": "flanker", "module": "mods/flanker.wasm", "api": 1 }]
}
```

- `format` is 1. Unknown fields are errors.
- `id` is 1 to 64 characters of `a` to `z`, `0` to `9`, `_` and `-`, starting with a letter or digit. `version` is `MAJOR.MINOR.PATCH`, each part 0 to 65535 with no leading zeros. `game` is the game's `NAME` (1 to 64 characters), and a pack for another game is refused. `title` is 1 to 80 characters and `description` at most 2000. `authors` has at most 16 entries and `license` is at most 200 characters.
- `requires` lists up to 64 pack ids that must be loaded before this one.
- `mods` lists up to 16 modules: a `name`, the `module` file's path in the pack, and the `api` version it was built for.

Every other file in the pack is data the game reads by path. Paths are lowercase ASCII with at most 16 components, each at most 64 bytes, 200 bytes in all, no component starting with a dot, and `pack.json` is reserved. `crates/samples/packs/dodge-tougher` is a small working pack: a manifest, a `dodge/tuning.json` that makes the chasers faster and more frequent, and one mod.

In code, load a pack and pack it back up with `Pack`:

```rust,fragment
use linterna::game::content::{Limits, Pack};

let pack = Pack::from_folder(Path::new("packs/dodge-tougher"), &Limits::DEFAULT)?;
let bytes = pack.to_lpak(true);                         // one file; true compresses it
let again = Pack::from_lpak(&bytes, &Limits::DEFAULT)?; // the same pack, checked again
let id = pack.hash();                                   // SHA-256 of the pack's contents
```

`Pack::from_folder` is not available when building for the web, where `Pack::from_lpak` takes the bytes you fetched, and `Pack::from_files(name, manifest_json, files, &limits)` builds a pack from a manifest and `(path, bytes)` pairs you hold in memory. A pack that is too large, has a bad manifest or a bad path is refused with an error naming the problem. `Limits::DEFAULT` allows 512 MiB per pack, 128 MiB per file, 65,536 files, a 64 KiB manifest, 16 mods of at most 4 MiB each in a pack, 64 packs in a set, 2048 MiB for a set and 64 mods in a set. `Limits::new(wanted)` lets a host lower these and never raise them.

## What a game reads: ContentSet

A `ContentSet` is the packs a session runs with, in load order. A later pack overrides an earlier one at the same path, and every pack must be for the same game. The game reads it by path and never touches the disk:

- `set.file(path)` gives the bytes of a file, or `None`. `set.text(path)` and `set.json::<T>(path)` read it as text or as a typed value (`Ok(None)` when the file is absent, an error when it is not valid).
- `set.list(prefix)` lists the paths under a folder. `set.packs()` gives the packs in order, `set.manifest()` gives each pack's id, version and hash (what a replay records), and `set.source(path)` gives the pack a file came from.
- `ContentSet::empty()` is no packs at all, which is what a game without any gets.

A game that supports packs overrides `Game::init_content`, which receives the config, the seed, the launch context and the set. Its default calls `init` (or `init_launched`) and ignores the set, so a game that does not override it is unchanged. Here is Dodge's, which reads a tuning file and loads the mods:

```rust,fragment
fn init_content(
    config: &DodgeConfig,
    seed: u32,
    _: Option<&LaunchContext>,
    content: &ContentSet,
) -> Result<DodgeState, ConfigError> {
    let mut config = config.clone();
    if let Some(t) = content.json::<Tuning>("dodge/tuning.json").map_err(|e| bad(e.to_string()))? {
        config.chaser_speed = t.chaser_speed.unwrap_or(config.chaser_speed);
    }
    let mut state = Dodge::init(&config, seed)?;
    state.mods = ModHost::new(&DODGE_MODS, content);
    Ok(state)
}
```

During play, `TickCtx::content()` gives the same set to `tick`. Keep what is read from content in the state or read it again from the set each tick: both are deterministic, because the set cannot change during a session.

A session is started with the set through `Session::with_content(config, seed, launch, set, snapshot_every)`, and read back with `session.content()`. Replays, saves and the other loaders have a matching form that takes a `ContentLibrary` (the packs a host has available, added with `add` and looked up by `get` or `resolve`): `Session::from_replay_in`, `SaveFile::into_session_in`, `Saves::load_in`, `Shell::load_session_in`, `Session::verify_in`, and for queries and bug-report tests `query::first_tick_in`, `spans_in` and `count_in` and `repro::reproduce_in` and `session_at_in`. The loaders without a library, such as `Session::from_replay`, refuse a replay that used packs, because they cannot supply them.

A replay (version 3) and a save (format 3) record the set's manifest: each pack's id, version and hash in order, plus the mods runtime when any pack has mods (`MODS_RUNTIME`). Loading with a library that lacks one of them, has a different version, has an extra pack, loads them in another order, or has a different mods runtime reports which, as a `Mismatch` of `Missing`, `Changed`, `Extra`, `Order`, `Runtime` or `Invalid`. A game's default behavior with no packs is exactly as before, and its replays carry no content record.

## Mods

A mod is WebAssembly that your game calls, written in any language that compiles to it (the sample is hand-written WAT). It runs on the `wasmi` interpreter, which is deterministic. You decide everything a mod can do by declaring an API, and the game stays in charge: a mod answers questions and queues commands, and the game validates and applies the commands with its own rules.

To use mods, turn on the `mods` feature of `linterna` (`features = ["mods"]` on the dependency). Its items are in the `mods` module of the facade; the fragments below name them without the prefix. Declare the API once:

```rust,fragment
use mods::{ModApi, ModHost, ModView};

static MODS: LazyLock<ModApi> = LazyLock::new(|| {
    ModApi::new(1)
        .hook("on_tick", &[], false, "Every tick while the player is alive.")
        .fact("survived", "Ticks survived so far.")
        .fact("player_x", "The player's x, in whole units.")
        .command("spawn", &["side", "along"], "One more chaser on an edge of the arena.")
});
```

- `ModApi::new(version)` starts an API at that version. `.oldest(n)` is the oldest mod `api` the game still accepts.
- `.hook(name, &params, returns, doc)` is a call the game makes into the mod: up to 4 parameters, each an `i64`, and `returns` says whether it gives back one `i64`. A mod may export any of the hooks, and a mod that does not export the hook being called is left out of that call.
- `.fact(name, doc)` is a number the game shows to the mod. `.table(name, &columns, max_rows, doc)` is a table of rows with up to 16 columns the mod can read. `.command(name, &params, doc)` is something the mod may ask for, with up to 4 integer arguments.
- Names are lowercase letters, digits and `_`, starting with a letter and at most 32 long, and a bad name panics when the API is built. `memory` is reserved as a hook name and `len` as a column name.
- `.limits(ModLimits)` sets the budgets. `.schema()` gives the whole API as JSON, for documentation or tooling.

The state holds a `ModHost`, made from the API and the content set, with `ModHost::none()` for a session without packs. Each tick the game fills a `ModView` with the current facts and rows and calls a hook:

```rust,fragment
let mut view = ModView::new(&MODS);
view.set_fact(0, i64::from(state.survived));   // facts by their index in the declaration order
let out = state.mods.call(&MODS, ctx, "on_tick", &[], &view);
for command in out.commands {
    // command.slot is the mod, command.kind the command, command.args its four integers.
    // Check them and apply them to the game with the game's own rules.
}
```

`call` runs the hook of every mod that exports it, in load order, and returns an `Outcome`: `results` (the integers hooks returned), `commands` (what the mods asked for, in order), `faulted` (the slots of mods that failed during this call) and `skipped` (mods the shared fuel could not pay for this tick). Keep the `ModHost` in a state field named `mods` that serializes only when not empty (`#[serde(skip_serializing_if = "ModHost::is_empty")]`) and hash it with `HashState`, so a state without mods has no trace of them. `mods::check_all(&api, &set)` loads every mod in a set and reports every problem at once, which is how a host checks a pack before using it.

From inside, a mod sees only what you gave it. Facts and table values are imports under the module names `fact`, `command` and `table` (`table <t>.len` and `table <t>.<column>(row)`), and a small set of host calls lives under `linterna`: `tick()`, `rand(low, high)`, `get(key)` and `set(key, value)` for the mod's own saved numbers (an `i32` key and an `i64` value; setting a value of 0 removes the key), `emit(kind, value)` for events (at most 64 per call) and `log(ptr, len)` for debug lines (at most 16 lines of 256 bytes a call). The sample mod, in text form, asks Dodge for one more chaser on the side the player is farthest from, every 120 ticks:

```text
(module
  (import "fact" "survived" (func $survived (result i64)))
  (import "fact" "player_x" (func $player_x (result i64)))
  (import "fact" "player_y" (func $player_y (result i64)))
  (import "command" "spawn" (func $spawn (param i64 i64)))
  (func (export "on_tick")
    (if (i64.ne (i64.rem_u (call $survived) (i64.const 120)) (i64.const 60))
      (then (return)))
    (call $spawn
      (select (i64.const 3) (i64.const 2) (i64.gt_s (call $player_x) (i64.const 0)))
      (call $player_y))))
```

### Limits and faults

The sandbox is strict because a mod comes from someone else. Floats are refused when the module loads, a module may not have a start function, recursion is capped at depth 512 and every limit is enforced, not advisory. The budgets in `ModLimits::DEFAULT` are 1,000,000 fuel per call, 2,000,000 per mod per tick and 8,000,000 for all mods in a tick, 4 pages (256 KiB) of memory, 256 KiB of data segments, 1024 stored keys and 256 commands per call. `ModLimits::MAX` is the ceiling a game may raise them to (100 million fuel per call and per tick, 400 million per tick for all mods, 64 pages, 4 MiB of data, 65,536 keys and 4096 commands), and the fuel limits must nest: call, then tick, then total.

A mod that traps, runs out of fuel, overruns a budget, issues too many commands or fails a host call is faulted. Its `FaultKind` is `Invalid`, `Trap`, `OutOfFuel`, `TickBudget`, `Limit` or `Host`. A faulted mod is never called again in that session and the others carry on, so one bad mod cannot stop a game. Each fault, each skipped call and each mod's events appear as events (`mod_fault`, `mod_skipped` and `mod`), and `session.mod_logs()` returns the log lines of the last step as `(slot, text)` pairs, for display only. Fuel makes the cost of a mod a number the replay reproduces, so a replay with mods verifies the same on every machine.

## Known gaps

- No host loads packs at %%ENGINE_VERSION%%. The window, the web build, the command line and the agent interface never call `Pack::from_folder`, `Pack::from_lpak` or build a `ContentSet`, and there is no `linterna` command to run a pack. `linterna pack build` writes a `.lpak` file from a pack folder and `linterna pack inspect` checks a folder or a file. A game or tool that wants packs loads them itself with the library calls above, and builds sessions with `Session::with_content`. The library is covered by the engine's tests and the Dodge sample.
- Online play does not carry packs. Every member of a match runs without content.
- Only Dodge in the engine's samples uses packs and mods, and `crates/samples/src/dodge.rs` is the model to copy.
- A game that supports content is responsible for validating it. The engine checks the pack's shape and the mod's sandbox, not what a tuning file means.
