# Linterna

A 2D and 3D game engine in Rust where every game replays exactly, so tests and AI agents can play it.

The same config, seed and inputs produce the same game, tick for tick, on every machine, as long as the game follows the [determinism rules](docs/GUIDE.md#the-determinism-rules): game state and logic are integer and fixed-point only, with no floats, no unordered iteration and no clocks inside a tick. The engine's own systems (physics, navigation, AI, tile worlds) follow them. A game is a plain Rust type you can run in a window, in a test without a window, in the browser or on a phone, and drive from an AI agent over MCP. Linterna is dual-licensed under MIT or Apache-2.0.

## What determinism gives you

**Tests that play the game.** A `Session` runs any game headlessly. Two runs with the same inputs must reach the same state hash, so a test can check gameplay without a window or a GPU:

```rust
use linterna::prelude::*;
use coin_rush::{Config, CoinRush};

#[test]
fn the_same_inputs_give_the_same_game() {
    let mut right = Inputs::default();
    right.players[0].axis = [1, 0];
    let play = || {
        let mut session = Session::<CoinRush>::new(Config::default(), 7, 60).unwrap();
        for _ in 0..300 {
            session.step(&right);
        }
        session.hash()
    };
    assert_eq!(play(), play());
}
```

A session can also `seek` back to any tick it has run, have its state edited to set up a situation (`with_state`), and be saved as a replay that `verify` re-runs, reporting the first tick that differs.

**Bug reports that replay.** Press F9 while playing and Linterna saves a folder with the run's replay, the state, a screenshot and a README. Anyone can watch the replay to see exactly what happened, and a test can load it to check the fix.

**Replays from the command line.** Record a headless run, watch it at double speed, and check that it still reproduces:

```sh
cargo run -p app --bin linterna -- game-run pong --ticks 3600 --record run.json
cargo run -p app --bin linterna -- play pong --replay run.json --speed 2
cargo run -p app --bin linterna -- game-verify run.json
```

**An interface for AI agents.** `linterna mcp` serves every registered game to an MCP client such as Claude Code, and `linterna repl` takes the same commands as JSON lines. An agent can open a game, step it with inputs, read its state by JSON pointer, fork it, rewind it, capture a PNG and verify a replay. From [docs/AGENT-INTERFACE.md](docs/AGENT-INTERFACE.md):

```text
{"command": "open", "game": "pong", "seed": 1}
{"response": "opened", "session": "s1", "tick": 0, "hash": "cf84ae67a9c9bf2a"}

{"command": "step", "session": "s1", "ticks": 600, "inputs": {"players": [{"axis": [0, 1]}]}}
{"response": "stepped", "tick": 600, "hash": "c77618a6943dd143", "events": [...]}

{"command": "fork", "session": "s1"}
{"response": "opened", "session": "s2", "tick": 600, "hash": "c77618a6943dd143"}
```

A test (`crates/app/tests/front_end_parity.rs`) runs those examples through the MCP server, the REPL and the Rust library and checks that all three give the same answers.

**Screenshots and clips without a window.** `linterna::screenshot` draws a session to a PNG through the same renderer the window uses, and `linterna::clip` turns a replay into an animated GIF.

## 3D

A 3D game is the same `Game` with one more draw method, so replays, tests, saves and the agent interface work unchanged. Turn on the `d3`, `skel3d`, `physics3d` and `nav3d` features for lit shapes and `.glb` models, shadows from the sun and from lamps, light that goes into skin, skeletal animation with inverse kinematics, joint limits, spring bones and cloth, deterministic rigid bodies and characters, and navigation over several floors. An agent can look at a scene from any camera and ask what floats, overlaps or cannot be reached. 3D is a preview. Start with [Your first 3D game](docs/site/3d/first-3d-game.md), or play a sample:

```sh
cargo run -p samples --features d3 --bin arena_3d       # first person, with physics and an animated character
cargo run -p samples --features d3 --bin tactics_25d    # sprites on a stepped 3D board
```

## What else is in the box

Sprites and Aseprite import, lights and cast shadows, particles, tile maps (square, isometric and hex), fixed-point physics, navigation meshes, AI helpers (state machines, behaviour trees, utility scoring), a UI toolkit for menus and dialogs, localization, sound with buses and effects, saves and cloud saves, achievements, leaderboards and friends, selling things, split screen, shaders that reload while the game runs, a profiler and a developer console. Two to four players can play online with rollback netcode through a relay you run yourself (`linterna netplay-server`). [docs/GUIDE.md](docs/GUIDE.md) covers these features.

## Quick start

Linterna is not on crates.io yet. Clone the repository and play a sample:

```sh
git clone https://github.com/Serious-Business-Software/linterna.git
cd linterna
cargo run -p samples --bin dodge        # survive the chasers
cargo test -p samples                   # every sample, played headlessly
```

Make your own game from the starter, a small complete game:

```sh
cargo xtask new coin_rush                              # crates/coin_rush, in this workspace
cargo xtask new coin_rush --path ~/games/coin_rush     # or a crate of its own, outside it
cargo run -p coin_rush                                 # play it
cargo test -p coin_rush                                # its tests, headless
```

A game outside the repository depends on your checkout's `crates/linterna` by path. Then read [docs/GUIDE.md](docs/GUIDE.md), which walks through a first game and every part of the engine.

## Platforms

| Platform | Status |
|---|---|
| macOS | Supported: window, audio, gamepads. `cargo xtask bundle pong --target mac` makes an app of a demo game |
| Linux | Supported: window on X11 or Wayland, audio through ALSA, gamepads through udev. The test suite runs on Linux for every change |
| Web | Supported: WebGPU, or WebGL2 as the fallback. `cargo xtask web pong` builds a demo game's page; your own game gets a small web crate (see [docs/GUIDE.md](docs/GUIDE.md#a-game-in-its-own-repository)) |
| iPhone and iPad | Preview: runs on the simulator and from Xcode on a phone, with game controllers, haptics and the safe area; it needs more device testing. See [docs/ios.md](docs/ios.md) |
| Android | Preview: builds debug APKs and Google Play bundles, and is the least tested platform. See [docs/android.md](docs/android.md) |
| Windows | Preview: `cargo xtask release` builds a `.zip` or an installer, from a Mac or Linux too, but nothing has been run or tested on Windows |
| Black and white handhelds | Preview: a game with a one-bit screen and a crank can be made and played on a computer. None has run on a device. See [the guide](docs/site/platforms/one-bit-handhelds.md) |

## Build requirements

- Rust 1.95.0, installed automatically from `rust-toolchain.toml`. Edition 2024.
- The browser target, which browser builds and the workspace's tests use: `rustup target add wasm32-unknown-unknown`. `cargo xtask web` installs the `wasm-bindgen-cli` version pinned in `Cargo.lock` when it is missing.
- A GPU, or a software Vulkan driver, for the tests that render screenshots.
- `cargo install cargo-deny` for the dependency check.
- On Debian or Ubuntu, the audio and gamepad headers and the software Vulkan driver (lavapipe):

```sh
sudo apt-get update && sudo apt-get install -y libasound2-dev libudev-dev pkg-config mesa-vulkan-drivers
```

macOS needs only the Xcode Command Line Tools.

Run the tests without opening real audio or gamepad devices, and the checks every change must pass:

```sh
LINTERNA_NO_DEVICES=1 cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check
```

## How it is built

Linterna is written mostly by AI coding agents, with a human owner reviewing and deciding. Every change is one small step: a failing test first, at most 300 changed lines of engine source, and a merge gate that checks tests, determinism, lint, dependencies and performance before the step lands. Every crate forbids `unsafe` code except three small native crates for Apple platforms and Android. Each step's plan and results are in [docs/LOG.md](docs/LOG.md), and the rules are in [docs/PROCESS.md](docs/PROCESS.md).

## Documentation

- [docs/GUIDE.md](docs/GUIDE.md): make a game, and every part of the engine
- [docs/AGENT-INTERFACE.md](docs/AGENT-INTERFACE.md): the MCP server, the REPL and the library interface for agents
- [docs/release.md](docs/release.md): release a game on the web, iOS, Mac and Android with one command, and write a builder for another system
- [docs/ios.md](docs/ios.md) and [docs/android.md](docs/android.md): phones and tablets
- [docs/cloud-protocol.md](docs/cloud-protocol.md): the cloud saves protocol
- [docs/joint-rules-format.md](docs/joint-rules-format.md) and [docs/cloth-format.md](docs/cloth-format.md): joint limits, springs, colliders and cloth in a `.glb`
- [docs/PROCESS.md](docs/PROCESS.md) and [docs/LOG.md](docs/LOG.md): how the engine is built, step by step
- [CONTRIBUTING.md](CONTRIBUTING.md): how to send a change

## License

Linterna is licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option. Unless you state otherwise, any contribution you submit for inclusion in Linterna, as defined in the Apache-2.0 license, is dual licensed as above, without any additional terms or conditions.

The bundled font `assets/fonts/AtkinsonHyperlegible-Regular.ttf` is Atkinson Hyperlegible by the Braille Institute, under the SIL Open Font License 1.1 (`assets/fonts/AtkinsonHyperlegible-OFL.txt`).

The video clip `crates/samples/videos/intro.ogv` is an original synthetic test clip under CC0-1.0 (`crates/samples/videos/README.md`).
