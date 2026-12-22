---
title: "Get Linterna"
weight: 10
description: "What you need to build Linterna, how to get the source at the release tag from GitHub, and how to run the first sample in a window and headlessly."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers what to install, how to get the source and how to check that it builds and runs. Linterna is a Rust workspace. You get it from GitHub, build it with Cargo, and make your game as a crate inside it or beside it. These pages describe version %%ENGINE_VERSION%%, tag `%%TAG%%`. It is a preview release: it is not on crates.io, so there is no `cargo add linterna`. The engine is licensed under MIT or Apache-2.0, at your option.

## What you need

- Git.
- Rust %%RUST_VERSION%%, with Cargo and the 2024 edition. The repository pins this exact version in `rust-toolchain.toml` (with the `rustfmt` and `clippy` components), and `rustup` uses that file in the checkout. If Cargo says the toolchain is missing, install it with `rustup toolchain install %%RUST_VERSION%%`.
- On Linux, the development headers that audio output and gamepad input build against: `libasound2-dev`, `libudev-dev` and `pkg-config`. On Debian or Ubuntu, `sudo apt-get install -y libasound2-dev libudev-dev pkg-config`. To run the tests that render screenshots on a machine with no GPU, also install a software Vulkan driver: `mesa-vulkan-drivers`.
- On macOS, the Xcode Command Line Tools. The audio and gamepad frameworks come with them, so nothing else is needed.
- A GPU that wgpu can use (Metal on a Mac, Vulkan or DirectX elsewhere) to open a game window or take a screenshot. Building, and testing a game with `Session`, need none.
- Optional, for browser builds: `rustup target add wasm32-unknown-unknown`.

## Get the code

Either clone the repository at the release tag:

```sh
git clone https://github.com/Serious-Business-Software/linterna.git linterna
cd linterna
git checkout %%TAG%%
```

Or download the source archive of the tag, `https://github.com/Serious-Business-Software/linterna/archive/refs/tags/%%TAG%%.tar.gz`, unpack it and enter the folder. Use the tag, not the default branch: the default branch moves on, and these pages describe only `%%TAG%%`.

## Run the first sample

From the repository root:

```sh
cargo run -p samples --bin dodge
```

A window opens with a top-down game: survive the chasers. WASD moves, Escape quits, and J or Shift starts again after you are caught. The first build takes a few minutes. Then run the samples headlessly, with no window, no sound device and no gamepad, as tests (`LINTERNA_NO_DEVICES=1` keeps the engine from opening audio or gamepad hardware):

```sh
LINTERNA_NO_DEVICES=1 cargo test -p samples
```

## Next

Make your own game from the starter in [Your first game](first-game.md). If you want an AI agent to play and test games for you, see the [agent interface](../agent/overview.md).
