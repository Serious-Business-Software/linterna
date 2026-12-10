# Linterna

Linterna is a deterministic fixed-point 2D game engine and agent workbench in Rust (edition 2024, pinned to Rust 1.95.0 in `rust-toolchain.toml`, `#![forbid(unsafe_code)]` across every crate).

To make a game, start with [docs/GUIDE.md](docs/GUIDE.md). `cargo run -p samples --bin dodge` plays a sample.

## Build requirements

### Toolchain

- Rust 1.95.0 (installed automatically from `rust-toolchain.toml`)
- Optional for browser builds: `rustup target add wasm32-unknown-unknown`

### Linux system dependencies

Desktop audio output (`cpal` via ALSA) and desktop gamepad input (`gilrs` via udev) require native development headers on Linux:

- `libasound2-dev` (ALSA development headers for `cpal`)
- `libudev-dev` (udev development headers for `gilrs`)
- `pkg-config` (used by Cargo build scripts to locate ALSA and udev)

On Debian or Ubuntu:

```sh
sudo apt-get update && sudo apt-get install -y libasound2-dev libudev-dev pkg-config
```

macOS uses CoreAudio and IOKit frameworks bundled with the Xcode Command Line Tools and needs no extra packages.

## Common commands

Run the test suite without opening real audio or gamepad hardware:

```sh
LINTERNA_NO_DEVICES=1 cargo test --workspace
```

Run formatting, lint, browser build, and dependency checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo check --target wasm32-unknown-unknown -p web
cargo deny check
```

Play Pong in a desktop window:

```sh
cargo run --bin linterna -- play pong
```

Use `cargo xtask bundle` to package Pong or Lantern for distribution.

```sh
cargo xtask bundle pong --target mac
cargo xtask bundle lantern --target web
```

The macOS command runs on a Mac and writes a host-native app under `dist/mac/`.
Opening the app starts the selected game. The build leaves distribution signing and notarization to the owner.
The web command requires the wasm target and the version of `wasm-bindgen-cli` pinned in `Cargo.lock`; `cargo xtask web` and the web bundle install that version with `cargo install` when it is missing or another version is installed.
It writes a static site under `dist/web-bundle/<game>/` with HTTP serving instructions.

`cargo xtask web <game>` builds one browser game into `dist/web/<game>/` with a wasm module carrying only that game's code and assets (`pong`, `lantern`, `survival`, `playground`, `wickwood`, `juice` or `knockabout`); `cargo xtask web` alone builds every game's folder quicker, all sharing one module with every game in it.

## Documentation

- `docs/AGENT-INTERFACE.md`: MCP, REPL, and library interface for driving games
- `docs/PROCESS.md`: development workflow, gate checks, and test immutability rules
- `docs/LOG.md`: step-by-step engineering log

## Third-party assets

- `assets/fonts/AtkinsonHyperlegible-Regular.ttf`: Atkinson Hyperlegible by the Braille Institute, under the SIL Open Font License 1.1 (`assets/fonts/AtkinsonHyperlegible-OFL.txt`).
