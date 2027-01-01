---
title: "Your first game"
weight: 20
description: "Play the sample games, make a new game from the starter with cargo xtask new, run its tests without a window, and learn the default keys and the parts of a game."
engine_version: "%%ENGINE_VERSION%%"
---

This page takes you from a fresh checkout to your own running game: play a sample, copy the starter under a new name, test it without a window, and see what each part of a game does and which keys the window gives it. Run every command from the repository root unless it says otherwise.

## Try the samples

These open a window:

```sh
cargo run -p samples --bin dodge        # top-down: survive the chasers
cargo run -p samples --bin platformer   # run, jump and collect coins
cargo run -p samples --bin tag          # two players on a split screen, with a minimap, a hit flash and a CRT
```

This plays every sample headlessly as tests, with no window, no sound device and no gamepad:

```sh
LINTERNA_NO_DEVICES=1 cargo test -p samples
```

Keys for player one: WASD to move, J or Shift for Action, Space for Start, Backspace for Back, Escape to quit. Player two uses the arrow keys. Gamepads work too. [Keys, buttons and Escape](#keys-buttons-and-escape) lists every default.

`crates/samples/src/dodge.rs` and `crates/samples/src/platformer.rs` are complete games of about 250 to 300 lines each, so reading one is a quick way to see a whole game.

For a game in 3D, read this page first and then [Your first 3D game](../3d/first-3d-game.md): the starter and the commands are the same.

## Start a game

Make a new game from the starter. This creates `crates/coin_rush`, which becomes part of this workspace, and runs its tests without a window or a sound device (`--no-default-features` leaves out the window code, so it builds quickly):

```sh run
cargo xtask new coin_rush
LINTERNA_NO_DEVICES=1 cargo test -p coin_rush --no-default-features
```

`cargo xtask new` only copies files: it prints where the game went, and it refuses a name that is not a lowercase letter followed by lowercase letters, digits or `_`, a name that is `starter`, `linterna`, `test`, `core` or `std`, and a folder that already exists. It copies `crates/starter`, a small complete game: move with WASD, a stick or the D-pad (the arrows belong to player two; the next section shows how to add them), collect coins before the clock runs out, press Action to play again. Everything named `starter` is renamed (`coin_rush`, and `CoinRush` for the game type). Of the starter's tests only four game-agnostic ones come along, in `tests/coin_rush.rs`: the same inputs give the same hash, the config survives a trip through JSON, the default config matches `coin_rush.json`, and a loaded save plays on like the original. The starter's own coin tests are left behind so nothing turns false as you change the gameplay.

Play it in a window:

```sh
cargo run -p coin_rush
```

To keep the game outside this repository, give `--path`. The result is a crate of its own with an empty `[workspace]` that depends on this checkout's `crates/linterna` by an absolute path, so run `cargo run` and `cargo test` in its folder:

```sh
cargo xtask new coin_rush --path ~/games/coin_rush
cd ~/games/coin_rush
cargo run
```

The game lives in `src/lib.rs`, so tests can use it, and `src/main.rs` plays it:

```rust,fragment
linterna::play::<coin_rush::CoinRush>(coin_rush::Config::default())
    .config_file(concat!(env!("CARGO_MANIFEST_DIR"), "/coin_rush.json"))
    .saves()
    .run()
```

To change the default keys for your game, add to them with `bind` or replace them with `bindings`:

```rust,fragment
use linterna::bindings::Action;
linterna::play::<CoinRush>(config)
    .bind(0, Action::MoveLeft, "key:ArrowLeft")   // player one also runs with the arrows
    .bind(0, Action::Action, "key:ArrowUp")
    .run()
```

Sources are written `key:<KeyCode>` (such as `key:KeyA`, `key:ArrowUp`, `key:Space`), `mouse:Left` or `pad:South`. `linterna::bindings::ActionMap::default()` holds the engine's defaults.

`linterna::play::<CoinRush>(config).action_map()` returns the bindings `run` will use as an `anyhow::Result<linterna::bindings::ActionMap>`, so a test can check them: `map.sources(0, Action::MoveLeft)` lists what moves player one left. `play` exists only with the default `window` feature, so a test that calls it must not use `--no-default-features`.

`config_file` keeps the config in `coin_rush.json` (written from `Config::default()` if missing). Edit and save it while the window is open and the game restarts on the new numbers; a file that does not load is reported in the terminal and play goes on. A file saved with the values the game already runs on restarts nothing. To tune by feel instead, with sliders over the running game, see [Tune a running game](../build/tuning-a-running-game.md). `.saves()` turns on progress saves for a game that implements `linterna::saves::SaveGame`, which the starter does, with F5 to quick-save and F8 to quick-load.

## Keys, buttons and Escape

A game never sees keys. Each tick it gets `inputs.players[p]` for four players: `axis` (`[x, y]`, each `-1..=1`, x right and y up) and `buttons`, a bitset of the `buttons::` constants. The window turns keys, mouse buttons and gamepads into those through the bindings: each `linterna::bindings::Action` is one axis direction or one button.

| `Action` | What the game sees | Player one | Player two | Gamepad (every player) |
|---|---|---|---|---|
| `MoveLeft`, `MoveRight` | `axis[0]` -1, 1 | A, D | Left, Right arrows | D-pad, left stick |
| `MoveDown`, `MoveUp` | `axis[1]` -1, 1 | S, W | Down, Up arrows | D-pad, left stick |
| `Action` | `buttons::ACTION` | J, Shift, left mouse button | `/` | South (A on Xbox) |
| `Start` | `buttons::START` | Space | Enter, keypad Enter | Start |
| `Back` | `buttons::BACK` | Backspace | none | Select |
| `Secondary` | `buttons::SECONDARY` | right mouse button | none | West (X on Xbox) |
| `Run` | `buttons::RUN` | Left Shift | none | Left trigger |
| `Interact` | `buttons::INTERACT` | E | none | East (B on Xbox) |
| `Sleep` | `buttons::SLEEP` | Z | none | North (Y on Xbox) |

Players three and four have the gamepad column only. The stick deadzone is 0.25. Left Shift is both Action and Run for player one, so a game that uses both should rebind one. In a `bind` or `bindings` source, keys use winit's `KeyCode` names: `KeyA` to `KeyZ`, `Digit0` to `Digit9`, `ArrowUp`, `Space`, `Enter`, `Escape`, `Backspace`, `Tab`, `ShiftLeft`, `ControlLeft`, `AltLeft` (and their `Right` forms), `Slash`, `Period`, `Comma`, `Semicolon`, `Quote`, `BracketLeft`, `BracketRight`, `Minus`, `Equal`, `Backquote`, `Backslash`, `Numpad0` to `Numpad9`, `NumpadEnter` and `F1` to `F12`. Mouse buttons are `mouse:Left`, `mouse:Right` and `mouse:Middle`; gamepad buttons are `pad:South`, `East`, `West`, `North`, `DPadUp`, `DPadDown`, `DPadLeft`, `DPadRight`, `LeftBumper`, `RightBumper`, `LeftTrigger`, `RightTrigger`, `Start`, `Select`, `LeftThumb` and `RightThumb`.

These keys belong to the window: F3 shows and hides the debug overlay (see [The debug overlay](../build/debug-overlay.md)), F4 switches it to the profiler and Backquote opens the developer console (see [Profiling and the developer console](../build/profiling-and-console.md)), F9 saves a bug report (see [Watching and replaying a run](../concepts/replays.md)), F7 opens the game's tools where it has them (see [Tune a running game](../build/tuning-a-running-game.md)), F6 rewinds in a debug build (see [Moments and rewind](../build/moments-and-rewind.md)), F5 and F8 quick-save and quick-load when the game turned on `.saves()` (and has not set `QUICK_SAVE_KEYS` to false), and Escape closes the window by default, before the game sees it. The window takes the presses of F3, F5, F8 and F9 before the game sees them. A game that pauses or goes back on Escape, as most games do, owns it with one line in its `Game` impl:

```rust,fragment
impl Game for CoinRush {
    // ...
    const ESCAPE: EscapeKey = EscapeKey::Back;
}
```

Escape then presses player one's Back button (as Backspace and the gamepad's Select do), so `buttons::BACK` is the game's pause or back key, and the window closes with its close button or the system's quit shortcut (Cmd+Q on macOS). `ButtonEdges` tells a press from a hold, so one press of Escape pauses once. `game::Shell` owns Escape this way. The browser player does the same: Escape is Back in a game that owns it, and does nothing in any other.


The generated `src/lib.rs` is a complete game: open it and edit it. The `Game` trait it implements has these required items:

```rust,fragment
impl Game for CoinRush {
    type Config = Config;   // Serialize, Deserialize and schemars::JsonSchema
    type State = State;     // Clone and Serialize (and Deserialize, for saves)
    const NAME: &'static str = "coin_rush";
    const TICK_RATE: u32 = 60;
    fn init(config: &Config, seed: u32) -> Result<State, ConfigError>;
    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx);
    fn hash(state: &State, h: &mut StateHasher);
    fn draw(state: &State, out: &mut DrawList);
    fn view(state: &State) -> View;
}
```

Each player's input is `axis: [i8; 2]` (clamped to -1..=1) and `buttons: u16`. `ctx.emit(kind: &'static str, id: u32, value: i32)` raises an event, and `ctx.emit_at` takes a `WorldPos` as a fourth argument.

## What each part does

- **`init`** builds the starting state from the config. Return `ConfigError::Invalid` with the field name for a bad config; agents and tools show it.
- **`tick`** advances one fixed step. `inputs.players[0]` holds the axis (`-1..=1` on each) and a button bitset; test buttons with `input.buttons & buttons::ACTION != 0`.
- **`hash`** folds the state into a hash. Include everything that affects play. Replays and tests compare these hashes. `h.write(&value)` writes any `HashState` value in one call: integers, `bool`, `Fx`, `WorldPos`, `TileCoord`, and `Vec`, `Option`, arrays, tuples and `BTreeMap`s of them. For your own types, `impl HashState for Guard { fn hash(&self, h: &mut StateHasher) { ... } }` rather than an inherent `pub fn hash`, which clippy's `should_implement_trait` flags.
- **`draw`** lists what to show: rects, circles, see-through fills, sprites, text and numbers in world units. The id (the first argument of `push`) should stay the same for the same thing across ticks, so the renderer can smooth motion between ticks.
- **`view`** says where the camera looks and how many world units fit half the screen height.
