---
title: "A title screen"
weight: 170
description: "game::Shell<G> wraps a game in a title screen, pause, settings and an end screen; how to draw your own title and where the shell is available."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers the shell: a title screen, pause menu, settings and end screen around a game. `game::Shell<G>` (`linterna::game::Shell`) wraps a game `G` and is itself a `Game` with the same config. The shell starts on a title screen with Play and Settings buttons. Escape, the Back button, Start (unless the game claims it with `Game::reserves_start`) or sending the app to the background pauses play, and the pause menu offers Resume, Settings and Quit to title. Settings has Master, Music and Effects volume sliders from 0 to 100 and a Back button; the shell passes them out through `Game::audio_settings`. When your game's `Game::run_end` returns `Some(RunEnd { title, details })`, the shell shows that summary with Replay this run and New run (a new run uses the next seed). Only gameplay advances the wrapped game's clock.

By default the title is the game's name. Implement `Game::draw_title` to draw your own logo, art or world behind the buttons. The Play and Settings buttons sit in the middle of the screen from y 280 down (a column 320 wide starting at x 480, one row every 60 units) and use draw ids below 100, so give your own title items ids of 100 and up. `game::shell::draw_heading(out, text)` writes a heading the way the shell does: the text at 48 px, centred at x 640, y 192, with draw id 0.

```rust,fragment
fn draw_title(_state: &State, out: &mut DrawList) {
    // Your art first, with ids of 100 and up, in either space.
    out.push(
        100,
        true,
        DrawItem::Circle { center: WorldPos::from_units(Fx::ZERO, Fx::ZERO), radius: Fx::from_int(3), color: Color::Orange },
    );
    linterna::game::shell::draw_heading(out, "Lamplight");
}
```

How a game reaches the shell at this version:

- The engine's command line plays any registered game inside a shell with `linterna play <game> --shell` (add `--save-slot <name>` to load and save the shell's save slot).
- A browser build registers its game with `web::GameEntry::shell` instead of `GameEntry::new`.
- In Rust, use `linterna::play_shell::<MyGame>(config)?.run()?`. It returns a window builder for `Shell<MyGame>`, so options such as `.seed(7)` and `.sounds(sounds)` go before `.run()`. The shell uses the game's ordinary `init`. Use `linterna::play` with the game directly for launch contexts or the game's `SaveGame` slots.
- If you already have a `Session<Shell<G>>`, pass it to `runtime::game_runner::play_shell`.

- Online play is off inside a shell whatever the wrapped game declares, and the wrapped game's `Game::ghost` (the F6 rewind ghost), `Game::ui` widgets and touch mode pass through.

The shell's menus use the immediate-mode `game::Ui` and require `Game::SCREEN` to equal `Screen::LANDSCAPE`. The menu buttons themselves are fixed in text, order and layout; only the art behind the title is yours to change. The shell's own menus declare no `Game::ui` widgets, so a screen reader cannot read or press them (the wrapped game's widgets are in its tree while it plays). A game that must work with a screen reader builds its own title menu with widgets (see [Screen readers](screen-readers.md)).
