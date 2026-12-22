---
title: "A game in its own repository"
weight: 270
description: "How to keep a game outside the engine checkout: cargo xtask new --path makes a standalone crate that depends on the engine by path, and the app, web and devtools crates support a larger layout."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers keeping a game in a repository of its own instead of inside the engine checkout. Linterna is not published on crates.io, so a game always depends on an engine checkout (by path, or by git tag or commit from the public repository at https://github.com/Serious-Business-Software/linterna), never on a version number from the registry. The engine is licensed under MIT or Apache-2.0, at your option.

## The quickest way: a standalone crate

From an engine checkout, make the game outside it:

```sh
cargo xtask new coin_rush --path ~/games/coin_rush
```

The name must be a lowercase letter followed by lowercase letters, digits or `_`; `starter`, `linterna`, `test`, `core` and `std` are taken. The command copies `crates/starter` to the folder you give (which must not exist yet), renames it to your game, and writes:

- `Cargo.toml`: a plain `version = "0.1.0"` and `edition = "2024"`, a `window` feature that is on by default (`cargo run` opens a window; without it the crate is simulation only, as tests and agents use it), and a `linterna` dependency written as `{ path = "<your engine checkout>/crates/linterna", default-features = false }`, with the absolute path of the checkout you ran the command in. It ends with an empty `[workspace]` table, so cargo does not look for an enclosing workspace.
- `src/lib.rs`: the game (a small coin-collecting round), `src/main.rs`: the window launcher, and `<name>.json`: the config that `cargo run` watches and reloads when you save it.
- `tests/<name>.rs`: only the game-agnostic checks (same inputs give the same game, the config round-trips through JSON, the default config matches the JSON file, a loaded save plays on like the original). The starter's own gameplay tests are not copied.

Run it with `cargo run` in the new folder. The crate has no `rust-toolchain.toml` and no `[lints]` section: use Rust %%RUST_VERSION%%, the version the engine is built with, because the new crate does not pin a toolchain itself. If you move or delete the engine checkout, change the `path` in `Cargo.toml`.

Without `--path`, `cargo xtask new coin_rush` makes `crates/coin_rush` inside the engine workspace instead, as a workspace member.

## Pinning the engine by git tag or commit

A game repository that must keep its hashes and tests stable until it moves the engine on purpose can depend on the engine by git and pin a tag or a commit, instead of a path. The repository is public. The engine crates a game names are taken from one checkout at that revision. To use this release, pin its tag:

```toml
[workspace.dependencies]
linterna = { git = "https://github.com/Serious-Business-Software/linterna.git", tag = "%%TAG%%", default-features = false }
app = { git = "https://github.com/Serious-Business-Software/linterna.git", tag = "%%TAG%%", default-features = false }
```

Use `rev = "<engine commit>"` instead of `tag` to pin an exact commit.

`app` has one default feature, `fixtures`, which brings the engine's own test games; `default-features = false` leaves them out. To move a game to a new engine, change the `tag` (or `rev`), run `cargo update`, and run its tests.

To change the engine and a game together, give cargo a config file with a `[patch]` section that points each engine package the game names at your checkout, and pass it with `cargo --config <file> test`. The patch changes the resolve, so run without `--locked` and restore `Cargo.lock` afterward. The engine's `cargo xtask downstream` does exactly this for the engine maintainers' own game repositories (it reads `xtask/downstream.txt`) before an engine release.

## Browser build, iOS app and the agent command line

These are not made by `cargo xtask new`; they are what a game repository can assemble from three engine crates, and the engine's own games use them the same way.

- Browser build: a small `cdylib` crate (built with `cargo rustc --crate-type cdylib`, so no `[lib]` section) whose `#[wasm_bindgen(start)]` function calls `web::register` with a `web::GameEntry`. Make the entry with `GameEntry::new::<MyGame>(name, config_json)`, `GameEntry::with_saves` for a game with saves in the browser, or `GameEntry::shell` for a game played inside a `Shell`, and add `.bindings(json)` for default key bindings and `.sounds(..)` for audio as needed. The page then starts the game by its name, as for a built-in game. `devtools::web::build` compiles the module and writes the pages into one folder.
- Agent command line: an `xtask` binary that builds an `app::Catalog` of the game (`app::Catalog::new().game::<MyGame>(include_str!("my_game.json"), "what it is")`, with `.preview()` to list it only in the catalog with previews and `.audio(..)` for default sounds with `play`) and hands the command line to `app::tool::main(catalog)`. The subcommands are then `run`, `capture`, `bench-frames`, `play`, `game-run`, `game-capture`, `game-state`, `game-verify`, `game-branch`, `repl`, `mcp`, `goals`, `rooms` and `pack` over that game, for example `game-run my_game` once your repository has a `cargo xtask` alias for that crate (the engine's own is `xtask = "run -p xtask --"` in `.cargo/config.toml`). Point an MCP client at the `mcp` subcommand (see [The agent interface](../agent/overview.md)).
- Build tooling: the `devtools` crate holds the functions behind `cargo xtask web`, `ios`, `assets`, `audio` and `scan-private` and `hooks`, so a game's xtask can offer the same commands without copying them (the engine's own xtask calls the same functions). An iOS project made by `ios --xcode` keeps the signing team out of git: `ios/<Name>/Config/Base.xcconfig` is committed with an empty `DEVELOPMENT_TEAM` and includes the untracked `Config/Local.xcconfig` you make from `Config/Local.xcconfig.example` (see [iOS](../platforms/ios.md)).

At the tag these pieces are verified in the engine's own code, but there is no generator for the full layout and no public example repository to copy.
