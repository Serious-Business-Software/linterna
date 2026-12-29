---
title: "Tune a running game"
weight: 365
description: "Change a game's config by hand while it runs: press F7 for a panel of sliders, drag, undo and press Done to write the config file. What a game needs for it, and how an agent makes the panel."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers on-demand tools: small panels that change a game's config while you play it. You ask an agent for one ("let me tune the jump"), it opens in your running game, you drag until it feels right, and Done writes the values to the config file. The tool stays in the project, and F7 opens it again without the agent.

The `platformer` sample has one. From the engine checkout, run this, press F7 and then Enter:

```sh
cargo run -p samples --bin platformer
```

## Use a tool

On a Mac whose top row is media keys, press fn and F7.

- F7 lists the game's tools. Pick one with the arrow keys and Enter, or click it. After that F7 opens the last one, and F7 closes it again.
- Drag a slider and the game changes as you drag. The game keeps running and keeps its keys, so you can jump while you tune the jump. Pause stops it.
- Undo and Redo step through your changes, one drag at a time. Revert goes back to the values the tool opened with.
- Apply writes your changes to the config file. Done writes them and closes the tool. Nothing else writes that file, and only the values you changed are touched: every other byte stays, so a diff shows just those.
- Closing with changes you have not applied asks first: Apply, Discard or Cancel. That goes for F7, another tool, an agent that closes it, the window's close button, and Escape where it closes the window. Discard puts the game back. A quit that does not ask the window first, such as Cmd+Q on macOS, drops them.
- Shift and F7 give the panel the keyboard, so that Tab, the arrows and Enter work its controls. Shift and F7, or Escape, give it back.

A value the game refuses changes nothing, and the game's message shows under the control. If you edit the config file while a tool is open, the panel takes the new values in, and asks when you both changed the same one.

## What a game needs

A config file, a folder for tools, and `Game::retune`. The first two are set where the game starts:

```rust
use linterna::prelude::*;

/// Plays `G` with its config in `config.json` and its tools in `tools/`, beside the game's `Cargo.toml`.
fn play<G: Game>(config: G::Config) -> Result<(), Box<dyn std::error::Error>> {
    linterna::play::<G>(config)
        .config_file(concat!(env!("CARGO_MANIFEST_DIR"), "/config.json"))
        .tools(env!("CARGO_MANIFEST_DIR"))
        .run()?;
    Ok(())
}
```

`retune` puts new values into the running game. Copy what the config tunes into the state, leave everything the player did, and return `true`:

```rust,fragment
impl Game for CoinRush {
    // ...
    fn retune(state: &mut State, config: &Config) -> bool {
        state.speed = config.speed;
        state.jump = config.jump;
        true
    }
}
```

The config has already passed `init`, and `state` is a copy that is used only when you return `true`. Return `false` when a change cannot be taken in halfway, such as another level size.

A game without `retune` works too, but it is not tuned by feel: when a drag ends, the engine plays the recorded inputs again from the start on the new values, and the same inputs can leave the player somewhere else. After ten minutes of play (at 60 ticks a second), or in a game with host services, it restarts instead.

A few more things to know:

- Tools are available on desktop. Debug builds support them by default. For a release build, add `tuning-tools` to the features on your game's `linterna` dependency. If you disable default features, enable `window` as well.
- Call `config_file` in any build where players should tune settings, including a release build with `tuning-tools`. The platformer sample sets it only in debug builds so a packaged copy uses its built-in values.
- A game that uses F7 itself sets `const TOOLS_KEY: bool = false;`.
- A run that was retuned has no replay from its first tick, since its inputs were played on more than one config. Restart, in the panel, begins one that has.
- Commit `tools/*.tool.json`. Ignore `.linterna/`, where the window and the agent leave each other messages, and `tools/prefs.json`, which is how you like the panel: its side, width, text size, theme, steppers in place of sliders, and whether the game pauses when a tool opens.

## How an agent makes one

A tool is a small data file: a title, the game's name, and up to 32 controls, each naming one config value. An agent writes it for you and opens it in your window with the `tool` command, then reads what you changed. Its actions, the kinds of control and the answers are in [The commands](../agent/commands.md#tool).

For the platformer sample the agent's root is the engine checkout, so it gives the folder too:

```json
{"command": "tool", "action": "open", "name": "jump", "dir": "crates/samples"}
```

You can write the file by hand as well. This is `tools/jump.tool.json` of the sample, with its first two controls. The config stores these numbers as raw Q16.16, which `as` says, and the panel shows them as decimals:

```json
{"title": "Jump", "game": "platformer", "blocks": [
  {"slider": "/jump_speed", "label": "Jump speed", "as": "fx_raw", "min": "0.2", "max": "0.6", "step": "0.01"},
  {"slider": "/gravity", "label": "Gravity", "as": "fx_raw", "min": "0.01", "max": "0.04", "step": "0.001"}]}
```
