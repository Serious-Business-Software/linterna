---
title: "Run in the browser"
weight: 10
description: "Build a Linterna game for the browser, serve it locally, register your own game with the web player, and what the browser build supports and does not."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers playing a Linterna game in a web page: how it is built, the files it makes, how to serve them on your own machine, how a game in its own repository plugs into the browser player, and what the browser build does not do yet. The browser runs the same simulation as the desktop. It draws into a canvas with wgpu (WebGPU when the browser has it, WebGL2 otherwise) on winit's web event loop, so a browser that has neither cannot run a game.

## What you need

- The wasm target for the pinned toolchain: `rustup target add wasm32-unknown-unknown` (run it inside the repository, so it picks the toolchain in `rust-toolchain.toml`, %%RUST_VERSION%%).
- The `wasm-bindgen` command line tool at exactly the version in `Cargo.lock`. The build checks this, and when the tool is missing or another version it runs `cargo install wasm-bindgen-cli --locked --version <locked version>` for you (this needs network access and takes a while the first time).
- Optionally `gzip` and `brotli`, which the build uses only to print the compressed size of the module.

## Build the engine's browser games

The engine's own browser games are Pong, Lantern, the playground, Teatime, the garden and the video demo. From the engine workspace:

```sh
cargo xtask web
cargo xtask web pong
cargo xtask bundle pong --target web
```

- `cargo xtask web` builds one wasm module that carries every game and copies it into one folder per game: `dist/web/pong/`, `dist/web/lantern/`, `dist/web/playground/`, `dist/web/teatime/`, `dist/web/garden/` and `dist/web/video_demo/`. It builds once, so it is quicker, but each page downloads every game.
- `cargo xtask web <game>` (one of `pong`, `lantern`, `playground`, `teatime`, `garden`, `video_demo`) builds a module that carries only that game's code and assets into `dist/web/<game>/`. It exits with an error that lists the choices for any other name.
- `cargo xtask bundle <game> --target web` (`pong`, `lantern`, `playground`, `teatime`, `garden` or `video_demo`) runs the one-game build and copies the result into `dist/web-bundle/<game>/` together with a short `README.md` that says how to serve it. The other target, `--target mac`, makes a macOS app and does not apply here. To release your own game, see [Release on every platform](releasing.md).

Every game folder holds the same three files: `index.html` (the game's page), `linterna_web.js` (the JavaScript glue) and `linterna_web_bg.wasm` (the module). Teatime's folder also has `embed.html` (the canvas and a Play button alone) and `play.js` (the script both of its pages share). The module is built with size-oriented release settings (`opt-level` `s`, LTO, one codegen unit, debug info stripped), and the build prints the module's size.

## Serve it on your machine

A page must be opened through an HTTP server, not as a file, because the browser loads the JavaScript module and the wasm over HTTP. Any static file server works as long as it sends `.wasm` files with `Content-Type: application/wasm` and `index.html`, the JavaScript and the wasm stay together. For example:

```sh
python3 -m http.server 8000 --directory dist/web/pong
```

Then open `http://localhost:8000/` in the browser. The engine's pages show a "Click to play" prompt: a game waits while its canvas does not have keyboard focus, so it never runs ahead before you have clicked in.

## Put a game on your own page

A page needs a `canvas` element with an id (and `tabindex="0"` so it can take keyboard focus), loads the module, and calls `start`. The module also exports a few helpers:

```js
import init, { start, status } from "./linterna_web.js";

await init();
start("game", "pong", 1, []);
console.log(JSON.parse(status()));
```

- `start(canvas_id, game, seed, sets)` plays `game` in the canvas. `sets` are config overrides, the same strings as `--set` on the command line (for example `/p1="bot"`). It returns at once and the game runs on the browser's event loop. Call it once per page; it throws if the canvas id or the game name is not found, and the page should show a message.
- `status()` returns a JSON string `{"tick", "hash", "checkpoint", "ended", "sleeping", "editing"}`: the running tick and state hash, the hash at the game's checkpoint tick (3600 by default, 600 for Lantern), how the game ended if it has (`kind`, `id`, `tick`) whether sleep fast-forward is active, and whether the player is typing into a text field (`editing`), so a page with keys of its own can leave them alone.
- `start_at_entry(canvas_id, game, seed, sets, entry)` is `start` with the first session at one of the game's `Game::LAUNCH_ENTRIES` (for a page address such as `play.html?entry=daily`). An entry the game does not declare, or any entry for a game without a launch context, throws an error that lists the valid names and nothing starts. `web::launch_entry(game, entry)` gives the same answer in Rust.
- `restart(sets)` starts a fresh session on the next frame from the default config and the new overrides.
- `set_bindings(json)` replaces the key and mouse bindings from an action-map JSON string. A game that sets `Game::ESCAPE` to `EscapeKey::Back` keeps Escape as Back beside them.
- `set_captions(on)` shows or hides sound captions. They are off until you call it, and only appear for a game that has sounds or announcement rules.
- `set_screen_reader(on)` turns the screen reader mirror on or off (see [Screen readers](../build/screen-readers.md)).
- `set_paused(paused)` stops and resumes ticking while the frame keeps drawing.
- `start_online(canvas_id, game, relay_url, name, action, code)` and `online_status()` play and report an online match (see [Online play](../build/online-play.md)). `start_moment(canvas_id, game, fragment, file_text)`, `moment_file(fragment)`, `moment_report(game, fragment, file_text)`, `request_moment_link()` and `take_moment_link()` open and make moment links, and `rewind_available()` says whether F6 rewind is in the build (see [Moments and rewind](../build/moments-and-rewind.md)).
- `game_replay_hash(game, replay_json)` and `game_save_hash(game, save_json)` verify a replay or a shell save for a game and return its final hash, or a string starting with `error: `.
- An element with the id `fallback`, if the page has one, gets the error text when the game cannot start.

## A game in its own repository

A game outside the engine workspace builds its own browser module. The repository has a small crate (for example `crates/<game>_web`) with no `[lib]` section whose `#[wasm_bindgen(start)]` function registers the game with the engine's browser player, and a `web/` folder with the page. `web::register` takes a `web::GameEntry`, which you make with `GameEntry::new::<G>(name, config_json)` for a game played as is, or `GameEntry::shell::<G>(name, config_json)` for a game played inside the shell (title, pause and saves, with the shell's bindings), or `GameEntry::with_saves::<G>(name, config_json)` for a game that implements `SaveGame` and keeps its own save slots (see [Saves](../build/saves.md)). The builder methods are `.checkpoint(tick)`, `.sounds(fn)`, `.ui_strings(fn)` and `.announcements(fn)` (string tables and extra announcement rules, see [Screen readers](../build/screen-readers.md)), `.bindings(json)` and `.unattended()`:

```rust,fragment
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(start)]
pub fn register_game() {
    web::register(
        web::GameEntry::shell::<CoinRush>("coin_rush", include_str!("../../coin_rush/coin_rush.json"))
            .sounds(|backend| coin_rush::sounds::sounds().player(backend)),
    );
}
```

The page then calls `start(canvas, "coin_rush", seed, [])` as above. `web::game_names()` lists the built-in games and the registered ones; a registered game cannot replace a built-in one of the same name. Registered games work with `restart`, `status`, the checkpoint tick and replay and save verification like the built-in ones. `.unattended()` makes a game run whether or not the canvas has focus, as a demo to watch does; by default a game waits for focus.

The module is built with `cargo rustc --crate-type cdylib` for the `wasm32-unknown-unknown` target, then `wasm-bindgen --target web --no-typescript` writes `linterna_web.js` and `linterna_web_bg.wasm` into the output folder. The engine's `cargo xtask web` and a game repository's own `xtask` do this with the same function, `devtools::web::build`, which also writes the pages you give it next to the module. See [A game in its own repository](../build/own-repository.md).

## What the browser build supports

- **Simulation.** The same game code and the same fixed-rate ticks as the desktop. The page can check this: Pong and Lantern have pages that compare the state hash after a fixed number of ticks with the desktop's value (`pong_bot_hash(ticks)` and `lantern_bot_hash(ticks)` are exported for that).
- **Keyboard and mouse**, through the shared bindings, plus F3 for the debug overlay (hidden at start).
- **Text fields.** A field in `Game::ui` takes typing, pasting and input methods such as Japanese with nothing on the page. While one is edited, the player focuses an invisible `<input>` it adds beside the canvas, which brings up a phone's keyboard, and the game keeps running. A finger that lifts on a field focuses the input while the browser still reports the touch, because an iPhone shows its keyboard at no other time (tried only with made-up touches in a desktop browser, not on a phone). Enter submits, as putting a phone's keyboard away does, Escape gives up, and then the canvas has the focus again. A page that wants its own box gives an `<input>` the id `linterna-text`, and the player uses and empties that one. Some browsers draw a ring around the canvas when it gets the focus back; `canvas { outline: none }` hides it.
- **Gamepads**, through the browser Gamepad API: pads with the standard mapping are read each frame, hotplug works without events, and `ctx.rumble` and `ctx.haptic` go to the pad's vibration actuator when the browser exposes one (best effort).
- **Vibration.** With no pad for player one, a rumble or a haptic vibrates the phone. Only Chrome and its relatives on Android can, after the player has touched the page, and never in another site's frame. Safari has no vibration, and Firefox on Android has it turned off.
- **Motion.** A game with `Game::MOTION` gets `Inputs::motion` from the browser's motion events. The page must be served over `https` (or from `localhost`). On an iPhone the browser asks the player when a finger lifts. In another site's frame, the frame needs `allow="accelerometer; gyroscope"`. It has been tried only in a desktop Chrome with made-up events, not on a phone. See [Tilt, shake and haptics](../build/motion-and-haptics.md).
- **Touch.** Every touch mode works as on a phone: `Controls` draws a stick and buttons, and `DualControls` and `Pinball` press keys for the buttons a game draws. A player can adjust them, and the layout is kept in `localStorage` as `linterna.touch.<game>`. Touches on the canvas are also turned into gestures (tap and drag) for UI panels and for bindings that use them, and a finger that lands on a widget presses no control. A game that sets `const TOUCH: TouchMode = TouchMode::Pointer` gets its first finger as the mouse pointer, holding the left button until it lifts (`TouchMode::PointerAndPinch` adds two fingers as the wheel, and `TouchMode::Fingers` gives the game up to five fingers). The canvas takes `touch-action: none`, so a tap or drag on it never zooms or scrolls the page. `Game::ORIENTATION` is not used there. See [Touch modes](../build/touch-modes.md).
- **Audio.** Sound plays through Web Audio for a game that has sounds (Pong and Teatime, or a registered game with `.sounds`). Browsers keep audio locked until the player does something, so the first pointer press or key press on the canvas unlocks it. Lantern and the playground are silent. Sound captions work when the page calls `set_captions(true)`. Bus effects (`set_effects` with a low pass, high pass, echo or reverb, see [Sound](../build/sound.md)) work too: while a bus has effects, its sounds go through the same software mixer as streamed sounds, so they sound like the desktop.
- **A page that changes size.** The player follows its canvas: the picture is right in the next frame, and touches that were down let go. It reads the insets again for a second after a resize or a turn of the screen.
- **Safe area and phones.** The player reads the page's `env(safe-area-inset-*)` insets and whether the device looks like a phone, and places the game's screen inside the safe area. It sets `Platform::mobile` and `Platform::safe_area` from them. On a phone `Platform::touch` is true and the last input starts as touch; after that `Platform::last_input` follows what the player uses, as in the apps.
- **Achievements, high scores and launch profiles** are kept in the page's `localStorage` (`linterna.progress.<game>`, and `linterna.profile.<game>` for a game that sets `LAUNCH_CONTEXT`). A record that cannot be read is copied aside to a key with `.unreadable` added, and play starts a new one.
- **Saves.** A game registered with `GameEntry::with_saves` (or `shell`) acts on `ctx.save_to`, `ctx.load_from` and `ctx.delete_save` and on the quick-save keys (F5 saves to the slot `quick`, F8 loads it, unless the game turns `QUICK_SAVE_KEYS` off or binds them), with the same toasts and refusals as the desktop window. Slots live in `localStorage`, one entry per slot (`linterna.save.<game>.<slot>`, `web::saves::WebSaves`), and a save is written at once. A game can also use `Saves` over `WebSaves` itself.
- **Online play.** The engine's Pong page shows a Play online button when it knows a relay (`?relay=wss://...`, or the development relay `ws://127.0.0.1:9300` on `localhost`), and browser and desktop players can share a room. Only Pong plays online in the browser; a registered game does not. See [Online play](../build/online-play.md).
- **Tab visibility.** After an offline game has started, hiding its tab records one input tick with `buttons::BACKGROUNDED`. The game then waits until the tab is visible, and the next live tick carries `buttons::RESUMED`. Games read both through `Inputs::lifecycle()`. A game registered with `GameEntry::shell` skips the background tick while a Shell menu is open. Moment playback keeps its recorded inputs.
- **Moment links and rewind.** A page can open a link such as `index.html#moment=...` at an exact tick of a recorded run, paused, and copy a link to the tick it shows. In a debug build, or a web build with the `web` crate's `rewind` feature, F6 pauses the game and opens a scrub bar over the last 30 seconds. See [Moments and rewind](../build/moments-and-rewind.md).
- **Developer tools.** F3 shows the debug overlay, F4 the profiler view and Backquote the developer console, as in the desktop window (see [Profiling and the console](../build/profiling-and-console.md)).
- **Screen readers.** A hidden DOM and ARIA mirror, off until the page calls `set_screen_reader(true)`. See [Screen readers](../build/screen-readers.md).
- **Strings and language.** `GameEntry::ui_strings` gives the game's string tables, and the locale is the page's `<html lang>`, else `navigator.language`, else `en`.
- **Config overrides and restart.** `sets` work as on the command line. Images and sounds are embedded at build time and do not reload while the game runs.

## What the browser build does not do yet

- Cloud saves do not run in the browser. `web` does not depend on the cloud crates.
- Browser storage is small, about 5 MiB a site, and some browsers (Safari) clear it after about a week without a visit, so saves and records there are not durable. A game registered with `GameEntry::new` keeps no save slots; use `with_saves` or `shell`.
- `linterna::data_dir` returns `None`. Touch controls were tried with simulated touches in a desktop browser, not on a phone, and online matches have none.
- Screen reader support is opt-in and untested with live readers by the engine's checks, and the engine's own pages have no toggle for it. The shell's menus are not in the tree. Sound captions and spoken announcements are the built-in alternatives to sound.
- Only the engine's Pong plays online in the browser.
- Only gamepads with the browser's standard mapping are read.
- A browser with neither WebGPU nor WebGL2 cannot run a game; the page should show a message, as the engine's pages do.
