---
title: "Determinism and random numbers"
weight: 10
description: "The three rules that keep a game's runs and replays identical (fixed-point numbers, seeded randomness, no clocks or hash maps), which of them the engine enforces, and how to draw random numbers inside and outside a tick."
engine_version: "%%ENGINE_VERSION%%"
---

This page explains what "deterministic" means for a Linterna game, the rules your game code must follow to stay that way, and how to draw random numbers. The promise is: the same config, the same seed and the same inputs always produce the same state hash on every tick. Replays, bug reports, seeking, saves and the agent interface all rest on it.

## How a game stays deterministic

A game is a function from its config, a seed and one `Inputs` per tick to a state. `Game::tick(state, inputs, ctx)` is the only thing that changes the state, and it gets nothing else: no clock, no window, no files. `Game::draw` and `Game::view` read the state but cannot change it, and the overlay, audio, shaders and screenshots never touch it. A `Session` runs one tick for each call to `step`, however long that takes, so wall time never enters the simulation. The window decides how many ticks to run per frame, then feeds the game the inputs it collected.

Each tick the game folds its state into a hash with `Game::hash`, and replays store that hash for every tick. If a run ever differs from the recorded one, the first tick whose hash differs is reported (see [Watching and replaying a run](replays.md); to ask a saved replay questions, see [Replay queries](../build/replay-queries.md)).

## The rules

Every rule below keeps a replay identical:

1. **No floats in game state or logic.** Use `Fx`, a fixed-point number stored in an `i32` with 16 fraction bits (`Fx::ONE` is one unit, raw value 65536, so a value reaches about plus or minus 32768 units), with `+ - * /`, and `Vec2Fx` and `WorldPos` for vectors and positions. Build values with `Fx::from_int(3)` or `Fx::parse("1.5")`. The operators never panic: `+` and `-` wrap on overflow, `*` floors the fraction and then wraps, and dividing by zero returns the dividend. A `WorldPos` is a chunk index plus a local offset inside a 1024 unit chunk, so precision does not drop far from the origin.
2. **All randomness comes from `ctx.rand(stream, id)`.** It is seeded from the session seed. Give each kind of draw its own `stream` and a changing `id`, such as a spawn counter. Outside a tick, such as building a level in `init`, use `Rng::new(seed)` (or `Rng::with_stream(seed, stream)`) for `below`, `range`, `chance`, `fraction`, `choose` and `shuffle`; it is integer only and replays the same draws for the same seed.
3. **No `HashMap` iteration, clocks or threads in `tick`.** Use `Vec` or `BTreeMap`. The standard `HashMap` visits its entries in a different order in every run, and a clock or a thread schedule is different every time.

Your game also has to hash everything that affects play. `Game::hash` is yours to write, and replays compare only what it covers. Fields that never change after `init` (the starter leaves out its copies of the config) can be left out, but anything that `tick` changes must go in. `h.write(&value)` accepts the integers, `bool`, `Fx`, `Angle`, `Vec2Fx`, `WorldPos`, `str` and `String`, and slices, `Vec`, `Option`, arrays, tuples and `BTreeMap`s of them. There is no impl for `f32` or `f64`, so a float cannot be hashed by accident.

### What the engine checks

The engine does not check your game's code unless you run `cargo xtask check-determinism <path>` on it. Nothing otherwise stops you from writing `f32` arithmetic or iterating a `HashMap` inside `tick`; the first sign of it is a replay that fails to verify, a run whose hash differs between two runs of the same inputs, or a test like the one in [Test it](../build/testing.md). The engine's own simulation crates (such as `fixed`, `sim`, `geom`, `physics`, `physics3d`, `skel3d`, `nav` and `world`) are scanned for float types and literals as part of the engine's own checks, and its scenario runs are compared across thread counts for identical hashes. Floats appear elsewhere in the engine, in rendering, window input and audio, but none of them feeds back into a state.

To read the date, what the device offers or a saved profile, do not call the system from `tick`. A game that sets `Game::LAUNCH_CONTEXT` receives a `LaunchContext` in `Game::init_launched`, which the host fixes when the session starts and stores in the replay.

### Serializing numbers

To store `Fx` or `Vec2Fx` in state or config, add `#[serde(with = "linterna::game::serde_fx")]` (or `linterna::game::serde_fx::vec2`, or `serde_fx::option` for an `Option<Fx>`). Positions use `linterna::game::serde_pos`. A config field also needs `#[schemars(with = "i32")]`. Values are written as raw integers, so `65536` is one unit.

## Random numbers in a tick

`ctx.rand(stream, id)` returns a random `u32` that depends only on the session seed, the current tick, `stream` and `id`. It holds no generator state, so calling it twice in one tick with the same `stream` and `id` gives the same number twice. To draw several different numbers in a tick, change the `id` (the thing being decided, such as an enemy number or a loop index) or the `stream` (the kind of draw, such as spawns or loot). Different streams never share values.

## Random numbers outside a tick

`ctx.rand(stream, id)` is `linterna::fixed::rand(seed, tick, id, stream)` with the session's seed and the current tick. Where there is no `TickCtx`, such as building a level in `init`, call it yourself with the seed `init` receives. `rand_below(r, n)` maps a random `u32` to `0..n` (and gives `0` when `n` is `0`):

```rust
use linterna::fixed::{rand, rand_below};

fn main() {
    let seed = 7;
    // Each of 64 cells holds a rock with a 30 percent chance, the same for the same seed.
    let rocks: Vec<bool> = (0..64)
        .map(|cell| rand_below(rand(seed, 0, cell, 1), 100) < 30)
        .collect();
    assert_eq!(rocks.len(), 64);
}
```

The same four numbers always give the same result, so pass a different `stream` for each kind of draw and a different `id` for each thing drawn.

Inside a tick, `ctx.seed()` gives the same seed `init` received (inside a `Shell`, the current run's), so generation that happens mid-run, such as building the next floor when the player takes the stairs, can use `Rng::new(ctx.seed() ^ floor)` or `rand(ctx.seed(), floor, cell, 1)` without keeping the seed in the state. A daily run that seeds its course from the date in `init_launched` should keep that course seed in its state, since the launch context is not available in `tick`.

When you want a sequence instead, `Rng` keeps the count for you. It is three numbers (seed, stream and how many draws it has made), so it is cheap to keep in a state and to hash with `h.write(&rng.draws())`. Its draws do not repeat the `ctx.rand` values for the same seed.

```rust
use linterna::prelude::Rng;

fn main() {
    let mut rng = Rng::with_stream(7, 3);
    let roll = rng.range(1, 7); // 1 to 6
    let mut rooms = [1, 2, 3, 4];
    rng.shuffle(&mut rooms);
    assert!((1..7).contains(&roll));
    // The same seed and stream replay the same draws.
    assert_eq!(Rng::with_stream(7, 3).range(1, 7), roll);
}
```

## Fixed-point cheat sheet

- `Fx` is a Q16.16 number in an `i32`. Make one with `Fx::from_int(3)`, `Fx::ratio(1, 4)`, `Fx::parse("0.25")` or `Fx(raw)`, and read the raw value with `raw()`. It supports `+ - * /`, `neg()`, `abs()`, `signum()` and every comparison, and `min`, `max` and `clamp` come from `Ord`.
- `Vec2Fx::new(x, y)` has public `x` and `y`, `add`, `sub`, `scale(Fx)` and `length_raw() -> u32` (the length as a raw Q16.16 value).
- `WorldPos` minus `WorldPos` gives a `Vec2Fx`, and `WorldPos` plus or minus a `Vec2Fx` gives a `WorldPos`. To work locally, subtract the origin you chose.
- `Rng::below(n: u32) -> u32` is in `0..n`, `Rng::range(lo: i32, hi: i32) -> i32` is in `lo..hi` with `hi` excluded, `chance(numerator: u32, denominator: u32) -> bool`, and `fraction() -> Fx` is in `0..1`.
