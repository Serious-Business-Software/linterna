# Make your first Linterna game

Linterna is a deterministic 2D engine: the same config, seed and inputs always produce the same game, tick for tick, on every machine. That makes games easy to test, replay and hand to an agent. This guide gets a game on screen and under test.

## Try the samples

From the repository root:

```sh
cargo run -p samples --bin dodge        # top-down: survive the chasers
cargo run -p samples --bin platformer   # run, jump and collect coins
cargo run -p samples --bin popfall      # aim, bank off the walls and pop three of a colour
cargo test -p samples                   # every sample, played headlessly
```

Keys for player one: WASD to move, J or Shift for Action, Space for Start, Escape to quit. Player two uses the arrow keys. Gamepads work too.

`crates/samples/src/dodge.rs` and `crates/samples/src/platformer.rs` are complete games of about 200 lines each. Copying one is the quickest start.

## Start a game

Make a crate next to the samples, for example `crates/mygame`:

```toml
# crates/mygame/Cargo.toml
[package]
name = "mygame"
version.workspace = true
edition.workspace = true
publish = false

[dependencies]
linterna = { path = "../linterna" }
serde = { version = "1", features = ["derive"] }
schemars = "1"
anyhow = "1"
```

A project outside this repository uses the same dependency with a path to `crates/linterna` in your checkout.

A game is a type that implements `Game`. Put the game in `src/lib.rs`, so tests can use it, and a tiny `src/main.rs` that plays it:

```rust
// src/lib.rs
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    /// Quarter units per tick.
    pub speed: i32,
}

#[derive(Clone, Serialize)]
pub struct State {
    #[serde(with = "linterna::game::serde_pos")]
    pub pos: WorldPos,
    pub speed: i32,
}

pub struct MyGame;

impl Game for MyGame {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "mygame";
    const TICK_RATE: u32 = 60;

    fn init(config: &Config, _seed: u32) -> Result<State, ConfigError> {
        let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
        Ok(State { pos: origin, speed: config.speed })
    }

    fn tick(state: &mut State, inputs: &Inputs, _ctx: &mut TickCtx) {
        let [x, y] = inputs.players[0].axis;
        let step = Vec2Fx::new(Fx::from_int(x.into()), Fx::from_int(y.into()));
        state.pos += step * Fx(Fx::ONE.raw() / 4 * state.speed);
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write_pos(state.pos);
    }

    fn draw(state: &State, out: &mut DrawList) {
        let half = Vec2Fx::new(Fx::ONE, Fx::ONE);
        out.push(1, false, DrawItem::Rect { center: state.pos, half, color: Color::White });
    }

    fn view(state: &State) -> View {
        View { center: state.pos, half_height: Fx::from_int(10) }
    }
}
```

```rust
// src/main.rs
fn main() -> anyhow::Result<()> {
    linterna::run::<mygame::MyGame>(mygame::Config { speed: 1 }, 1)
}
```

`cargo run -p mygame` opens the window.

## What each part does

- **`init`** builds the starting state from the config. Return `ConfigError::Invalid` with the field name for a bad config; agents and tools show it.
- **`tick`** advances one fixed step. `inputs.players[0]` holds the axis (`-1..=1` on each) and a button bitset; test buttons with `input.buttons & buttons::ACTION != 0`.
- **`hash`** folds the state into a hash. Include everything that affects play. Replays and tests compare these hashes.
- **`draw`** lists what to show: rects, circles, sprites, text and numbers in world units. The id (the first argument of `push`) should stay the same for the same thing across ticks, so the renderer can smooth motion between ticks.
- **`view`** says where the camera looks and how many world units fit half the screen height.

## The determinism rules

Every rule below keeps a replay identical:

1. **No floats in game state or logic.** Use `Fx`, a fixed-point number (`Fx::ONE` is one unit), with `+ - * /`, and `Vec2Fx` and `WorldPos` for vectors and positions. Build values with `Fx::from_int(3)` or `Fx::parse("1.5")`.
2. **All randomness comes from `ctx.rand(stream, id)`.** It is seeded from the session seed. Give each kind of draw its own `stream` and a changing `id`, such as a spawn counter.
3. **No `HashMap` iteration, clocks or threads in `tick`.** Use `Vec` or `BTreeMap`.

To store `Fx` or `Vec2Fx` in state or config, add `#[serde(with = "linterna::game::serde_fx")]` (or `serde_fx::vec2`). Positions use `linterna::game::serde_pos`. A config field also needs `#[schemars(with = "i32")]`. Values are written as raw integers, so `65536` is one unit.

## Test it

A `Session` runs the game without a window:

```rust
// tests/mygame.rs
use linterna::prelude::*;
use mygame::{Config, MyGame};

#[test]
fn holding_right_moves_right_and_replays_the_same() {
    let mut right = Inputs::default();
    right.players[0] = PlayerInput { axis: [1, 0], buttons: 0 };
    let play = || {
        let mut session = Session::<MyGame>::new(Config { speed: 2 }, 1, 60).unwrap();
        for _ in 0..60 {
            session.step(&right);
        }
        session
    };
    let (a, b) = (play(), play());
    assert_eq!(a.hash(), b.hash());
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    assert_eq!((a.state().pos - origin).x, Fx::from_int(30));
}
```

`session.seek(tick)` jumps back to any earlier tick, and `session.record()` saves a replay.

## Sound

Emit an event from `tick` with `ctx.emit("hit", id, value)`. Map events to sounds in an audio config and play with sound:

```rust
let sounds = linterna::Sounds::new(include_str!("../audio.json"))
    .file("hit", include_bytes!("../assets/hit.wav"));
linterna::play::<MyGame>(config).seed(1).sounds(sounds).run()
```

```json
{ "sounds": { "hit": "assets/hit.wav" },
  "events": { "hit": { "sound": "hit", "bus": "sfx", "volume": 0.8 } } }
```

`crates/pong/audio.json` shows music, panning and falloff.

## Sprites

List your images in an `assets.json` and run `cargo xtask assets`. It packs them into an atlas and writes a `sprites.rs` with one `SpriteId` constant per image (add `pub mod sprites;` to your crate). Draw one with `DrawItem::Sprite`. A crate that depends on `linterna` gets a table that imports through the facade. `crates/samples` is a working example: its art was drawn with a pixel-art tool, exported as horizontal sprite sheets of 16 by 16 frames, and listed with `"frame": [16, 16]`.

## The rest of the engine

Everything is reachable through `linterna`:

| Module | What it gives you |
|---|---|
| `linterna::world` | Chunked tile maps, path finding, raycasts, line of sight, noise |
| `linterna::physics` | Rigid bodies, contacts with tile maps, joints, a character controller |
| `linterna::scene` | Node trees with transforms, components and prefabs |
| `linterna::locale` | String tables, plurals, number formatting and text direction |
| `linterna::game` | Cameras, animation clips, particles, parallax, UI panels and text |

Path finding on navigation meshes, behaviour trees and state machines, autotiling, and Tiled and LDtk import are landing next.

## Known gaps

- Assets are embedded at build time; there is no hot reload yet.
- New games are not yet listed in the `linterna mcp` agent server; that needs an entry in `crates/app/src/registry.rs`.
