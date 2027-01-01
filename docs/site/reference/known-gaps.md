---
title: "Known gaps"
weight: 10
description: "What does not work yet in this version, stated plainly: platforms and services, content packs and mods, online play, accessibility, asset reload and the limits of the agent interface. Read this to learn what not to rely on."
engine_version: "%%ENGINE_VERSION%%"
---

This page lists what does not work yet in %%ENGINE_VERSION%%. Each item says what is missing and, where there is one, the way around it.

## Platforms and services

- The App Store is tested only against Xcode's test store in the iOS simulator: not on a device, in the Apple sandbox or in a launched Mac app. Google Play is written and builds, but it has not run on a device or an emulator, and no purchase was made. A consumable that is refunded after it was used keeps its units. A game sold as a direct download can sell through a server of your own with `store_http`: the engine has only its half, no real payment provider has been tried, and it does not work in the browser. See [Selling things](../build/selling-things.md).
- Video is a preview. Only the desktop has been watched and heard; the web, iOS and Android have not. The web player decodes on its one thread, so long or large clips can stall a frame. Windows is untested and has no packaging step for clips. See [Video](../build/video.md).
- Game Center and Google Play Games are new, and nobody has signed in with either. Game Center was built and spoken to with no player signed in; Play Games was built once, but its Kotlin was changed a little afterwards and that version has not been compiled, and it has not run on a device or an emulator. Daily and weekly lists, Game Center challenges and a friends screen on Android are missing. See [Leaderboards and friends](../build/leaderboards-and-friends.md).
- In the browser, saves work only for a game registered with `web::GameEntry::with_saves`; they live in `localStorage` (one entry per slot), which browsers limit (often about 5 MiB) and may clear (Safari after seven days without a visit). See [Saves](../build/saves.md).
- Cloud saves do not run in the web player. Where they do run, the HTTP backend keeps its device token in the game's own save store (the reserved slot `linterna-cloud-auth`), not in the system keychain.
- Saves have no screenshot thumbnails.
- Touch controls in the browser player, and the screen that adjusts them everywhere, have not been tried on a real phone, and online matches in the browser have no touch controls. See [Touch modes](../build/touch-modes.md).
- Screen reader support is new and untested with live assistive technology on every platform: the checks are automated tree snapshots and replay tests, and the live per-platform checks in the engine's accessibility checklist are manual. The `Shell`'s own title, pause and settings menus declare no widgets, so a screen reader cannot read them. See [Screen readers](../build/screen-readers.md).
- Android is a preview and the least tested platform: the record shows a check on an emulator only, not on a real device or with TalkBack. See [Android](../platforms/android.md).
- Following a window that changes size or an iPhone Duo that folds has not been tried on a device. An iPad does not follow `Game::ORIENTATION`: the game turns with it. A game with `Game::MOTION` asks iPadOS 26 and later to hold the screen, which iPadOS may refuse, and before that it can turn in play. Neither has been looked at on an iPad. A game is told of a fold on iPhones only, not on Android or in a browser. Widgets are laid out in the frame and do not avoid the fold. See [Portrait games and phones](../build/portrait-and-phones.md#windows-that-change-size-and-folding-phones).
- Games for a black and white handheld have not run on a real device, so their speed there is unknown. They can be packaged for the Playdate, with a project that is not public yet. The web player draws them in colour. See [Black and white handhelds](../platforms/one-bit-handhelds.md).
- Platform ports cover drawing only: no port can run a game in a window yet. See [Platform ports](../platforms/porting.md).
- Linux and Windows releases are new. The Windows program has not been run on Windows, and the packages, the installer and signing have not been tried with the real tools. Pages packaged for Poki and CrazyGames have not been uploaded to either. See [Release on every platform](../platforms/releasing.md).
- `cargo xtask release` builds the files and uploads nothing. A Mac zip for direct distribution is signed but not notarized.
- The shell and its menus work only on the landscape screen. The shell's menu text and layout are fixed.
- Only the default font ships, and a frame draws one font.
- Shader hot reload is not available on the web or on iOS.
- A render plan holds at most 4 cameras, 8 targets and 8 passes. Extras are dropped with a warning.
- The cloud device token is stored as plain text in the save store.
- Signing out while offline leaves the server token valid.
- Conflicts are decided by the device clock.
- The reference server is not part of the repository at this tag, so its behaviour is not documented here.

## 3D

- 3D is new and off by default. It has been drawn on macOS, on the Linux test machines, in a desktop browser and on one iPhone 17 Pro, which held 60 frames a second in short tests. It has not been measured on an older phone, on Android, in a phone's browser or on an older graphics card.
- One directional light works, with one shadow map for the whole scene. Only the first eight point and spot lights are used unless the scene sets [more light](../3d/lighting.md), and they shine through walls unless it sets [shadows from lamps](../3d/lighting.md#shadows-from-lamps), for at most eight in a view. Shadows from lamps were drawn right in a small test scene in desktop Chrome with WebGL2. Neither more light nor shadows from lamps has been tried on a phone, and the light between surfaces not in a browser either.
- The built-in edge smoothing works on the finished picture, so things thinner than a pixel can still flicker as they move. Shiny materials can reflect only the sky. Both effects can be disabled in [the 3D draw list](../3d/drawing.md#sky-fog-and-tone). Light goes into [skin and wax](../3d/models-and-animation.md#skin-wax-and-leaves) only in packed models, and through thin parts in the sun only while its shadow map is fine enough, which it is not in a wide scene. That has not been tried on a phone or in a browser. Things out of a camera's view are left out, but things hidden behind others are drawn. A large model is loaded whole unless it is [streamed](../3d/drawing.md#stream-a-huge-model), which saves no download in a browser and leaves textures whole. [Clusters](../3d/drawing.md#large-models) and streaming have not been tried on a phone or in a browser.
- Ground that players dig has no path finding, so nothing finds its own way through a cave yet. Bodies and characters stand in it only when a physics world owns it, and a ball does not roll on it as evenly as on a height field. A fast box with `ccd: true` can start to spin when it hits the ground flat, as it can on any other floor. It has one colour for each material, no textures, and no simpler version for the distance. See [Limits](../3d/digging.md#limits).
- Clouds of Gaussian splats have been tried only with files made by code, not with a real scan. Only a `LiveSplatCloud` takes light from the game, and it shines no sharper than at a roughness of 0.3. See [Limits](../3d/splats.md#limits).
- Meshes made while the game runs have no simpler versions for the distance and no morphs. One with a skeleton can use at most 64 of its bones, and has not been tried on a phone or in a browser yet. One made from a shape has cells of an eighth of a metre at the smallest. See [Limits](../3d/generated-meshes.md#limits).
- Blobs, the soft bodies whose balls melt together, are no colliders, have no textures and cast no shadow when they are see-through. See [Limits](../3d/blobs.md#limits).
- Splats, ground that players dig, blobs, meshes made while the game runs and debug lines have not been tried on a phone or in a browser.
- Models come in as `.glb` only, with PNG textures. Some glTF extensions are read in part, with a warning.
- There is no 3D editor. A level is JSON or code. A level file has no node for a particle emitter, ground that players dig, a blob or a mesh made while the game runs. Make the emitter in `init`, and push the others in `draw_3d`.
- 3D particles have a hard edge where they meet anything but their own flat floor, and cast no shadows. Lit ones take those of point and spot lights, but not the sun's. Their look on a phone has not been checked, and Safari has not been tried. See [Limits](../3d/particles.md#limits).
- `spatial_check` uses bounding boxes, not exact shapes. Its reachability rules take a height and a radius of your own, but the step height and the slope are fixed at 0.35 and 45 degrees.
- Springs do not push each other, and cloth does not touch cloth or push back on what it touches. A collider that moves further than its own radius in a tick can pass through a spring. There is no record of joint limits, springs or cloth on a phone. See [Models and animation](../3d/models-and-animation.md#coats-cloaks-and-skirts).

## Online play, packs and mods

- Online play goes through a relay only (no direct links). A player who leaves ends the match after 10 seconds, with no drop-in or rejoin, and there are no game sounds online. Only Pong is wired into `linterna online` and the web page; another game needs one line in each. Players do not authenticate each other, and the relay is trusted to forward bytes faithfully, so play over `wss://` and only through relays you trust. See [Online play](../build/online-play.md).
- Content packs and mods work in sessions, replays, saves, `Shell`, replay queries and tests, but no host loads them yet: the window, the web player, the phone apps and `linterna mcp` have no pack folder, picker or `packs` argument. `linterna pack` only builds and inspects packs. Online play does not carry content, and moment links refuse content. See [Mods and content packs](../build/mods-and-content-packs.md).
- Motion sensors, named haptics and `TouchMode::Fingers` have been tried on one iPhone 17 Pro, and not on an iPad, on Android or in a phone's browser. The Kotlin behind the first two on Android has been compiled and never run. See [Tilt, shake and haptics](../build/motion-and-haptics.md).
- Playing with the eyes, blinks and the head has been tried on one iPhone 17 Pro only. No iPad has been tried, and Android and the browser do not have it. See [Eyes and face](../build/face-and-eyes.md).
- Online play carries neither motion nor fingers, nor a face or a crank. A moment link carries only about eight seconds of play with motion; a longer run needs its file. An older engine refuses a recording that has either.
- The engine cannot rumble a pad that is connected to a phone; the phone plays instead. iPads have no haptics, and in the browser only Chrome and its relatives on Android can vibrate the phone.
- Android projects generated by an earlier engine have no motion and no named haptics until they are generated again.
- There are no turning or two-finger dragging gestures: `TouchMode::PointerAndPinch` only zooms, and with `TouchMode::Fingers` a game works them out itself.

## Assets and reloading

- Images and sounds are embedded at build time. In a debug build, `Play::asset_dir` reloads repacked atlas pages and changed sound files while the game runs (not on the web, iOS or Android, and not when an image changed size). A config file passed to `linterna play` reloads when it changes, and shaders reload when the game sets a shader folder (not on the web, iOS or Android).

## The agent interface

- The `linterna` program knows only the games compiled into it: `pong` and `lantern`, and with `--previews` also `particles`, `particles_3d`, `physics-fixture`, `dig`, `dodge`, `platformer`, `skel_demo`, `tactics`, `tactics_25d` and `arena_3d`. A new game made with `cargo xtask new` is not listed in `linterna mcp`, `linterna repl` or `linterna game-capture`. There are two ways to open it from an agent: add one `game::<MyGame>(config, description)` entry to the `GAMES` table of `crates/app/src/registry.rs` (and the crate as a dependency of `crates/app`), which means editing the engine, or, for a game in its own repository, build an `app::Catalog` of your games in a small `main` and call `app::tool::main(catalog)`. Tests, `Session` and `linterna::screenshot` need none of that.
- Of the games in the `linterna` program only the preview `tactics` declares widgets, so for the others the `ui` command returns an empty list and a `ui` action in `step` is dropped with the reason `no_tree`.
- The agent cannot play in real time or see a window: it steps whole ticks with inputs it gives, and reads state, hashes and PNG captures. `capture` needs a GPU (a software one is enough) and fails with the `capture` error without one. `play` and `run` are for people and open a window.
- `step` returns every event the game emitted during the step unless you pass `max_events`.
- Limits: at most 1,000,000 ticks in one `step` or `load`, and no session, `seek`, `save` then `load`, or `verify` goes past tick 10,000,000.
- A saved replay is pretty-printed JSON, about 500 bytes per tick, unless `save` is given `compact`.
- Over MCP, a cancelled call gets no result at all (the protocol forbids it), so the client sees it as cancelled. Send `hash` afterwards to see where the session stopped. Game commands on one server run one at a time; wait for an answer before sending a call that depends on it.
- The MCP server runs over standard input and output only.

## Making games

- Desktop on-demand tools (F7) have automated tests that run without a window. They still need a manual window test. Quitting with Cmd+Q drops changes you have not applied, without asking. See [Tune a running game](../build/tuning-a-running-game.md).
- `cargo xtask new` makes a single standalone crate. There is no generator and no public example for the web, iOS or agent-catalog layout.
- `physics`, `scene`, `locale` and `nav` have no guide page at this version.
- Sound captions are off by default. A caption is localized only when its event names a `caption_key`.
- `cargo xtask check-determinism <path>...` (and the engine's own gate for its deterministic crates) scans Rust source syntactically for floats, `HashMap`, and `HashSet`, skipping comments, literals, `target/`, and top-level `tests/`. It does not expand macros, follow type aliases, inspect dependencies outside the scanned paths, or detect clocks and threads.
- Screenshots and clips need a GPU, and their pixels are not byte-stable across GPUs.
- A session made with `Session::resume` cannot produce a replay.
- `linterna play --record` writes its file when the window closes. On a Mac, Cmd+Q ends the program first, so close the window instead.
- The agent `verify` refuses a replay of more than 10,000,000 ticks, and `load` one of more than 1,000,000.
- The engine lowers 3D detail and frame rate for heat, Low Power Mode and Battery Saver only on iPhone, iPad and Android. It does not lower them because frames are late on a cool phone, and a browser reports no heat. A cool iPhone 17 Pro held 60 and 120 frames a second in the engine's speed test; lowering for heat or power saving, and everything on Android, have not been tried on a phone. See [Detail and frame rate on a phone](../3d/drawing.md#detail-and-frame-rate-on-a-phone).
- The cast shadows of 2D lights are limited per frame: 16 shadow-casting lights and 2048 occluder edges, and soft penumbra only on `Quality::Full`. See [Normal maps and shadows](../build/normal-maps-and-shadows.md).
- Skeletal animation draws between ticks along straight lines from one tick's pose to the next, so a fast limb swing at a low tick rate is drawn along chords. See [Skeletal animation](../build/skeletal-animation.md).
