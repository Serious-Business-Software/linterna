---
title: "Build a game"
weight: 30
description: "Every part of making a game, one topic per page."
engine_version: "%%ENGINE_VERSION%%"
---

Every part of making a game, one topic per page.

- [Test it](testing.md): Test a game headlessly with Session: step it with chosen inputs, read and edit its state, check hashes and events, seek, and record and verify a replay.
- [Debug a run](debug-a-run.md): Find out why a headless run did something unexpected: record a run per tick with Trace, compare two runs in lockstep with compare_runs, and A/B a config change with session_with.
- [Screenshots without a window](screenshots.md): Draw a session's state to a PNG with linterna::screenshot, or a replay to an animated GIF with linterna::clip or cargo xtask clip, all with no window but a GPU.
- [The debug overlay](debug-overlay.md): Show the debug overlay with F3 (frame and tick times, draw items, tick and state hash), start it shown, turn the key off for a game, and read the same numbers without a window.
- [Light and background](light-and-background.md): Set the scene's background colour and ambient light level with two Game methods, add point lights with DrawItem::Light, and choose how ambient maps to brightness.
- [Colour vision filters](colour-vision-filters.md): Offer colour-blind players a filter with one call to RenderPlan::color_filter, and keep their choice in the game's config.
- [Screen space](screen-space.md): Draw scores, menus and other items on a fixed virtual screen with out.push_in(Space::Screen, ...) instead of in the world.
- [Portrait games and phones](portrait-and-phones.md): Pick a portrait virtual screen with const SCREEN: Screen, and how the runner places it on phones and desktop windows.
- [Colour and see-through shapes](colour-and-alpha.md): The Color palette, Color::Rgba for any colour with alpha, DrawItem::Fill for see-through shapes, and blend modes.
- [Sprites](sprites.md): Pack images and Aseprite files into an atlas with cargo xtask assets, and draw sprites and animation clips from the generated sprites.rs.
- [Particles](particles.md): linterna::game::particles::Emitter keeps deterministic particles in your state; tick it, burst it from events and call draw.
- [Platformer jumps](platformer-jumps.md): Give a platformer coyote time, jump buffering, variable jump height and a heavier fall with Jump and JumpConfig, so the game only moves and collides its player.
- [Hit stop and slow motion](hit-stop.md): Freeze or slow your game's update for a few ticks with TimeScale, for hit stop and slow motion that replays and seeks reproduce exactly.
- [Game feel](game-feel.md): The small pieces that make hits land: screen shake, hit sparks, effects of your own type, and hit stop, all saved, hashed and replayed with the game state.
- [Text that reads over anything](readable-text.md): Draw text with a drop shadow or an outline using DrawItem::StyledText, scaled text sizes, and font chains with fallbacks.
- [Split screen, render targets, shaders and post effects](split-screen-and-shaders.md): Game::render describes how a frame is drawn, apart from what is drawn: cameras with viewports, offscreen render targets, post passes, scene transitions and your own WGSL shaders.
- [Menus, panels, dialogs and inventories](menus-and-panels.md): Declare menus, panels, modal dialogs, inventories with drag and drop, and typewriter dialogue boxes with Game::ui, as replayable state that agents and bug reports see too.
- [A title screen](title-screen.md): game::Shell<G> wraps a game in a title screen, pause, settings and an end screen; how to draw your own title and where the shell is available.
- [Sound](sound.md): Play sounds and music from game events with an audio config: buses, music and stop events, looping, spatial falloff, captions, Ogg encoding and streaming.
- [Video](video.md): Play Ogg Theora clips as cutscenes, menu loops and screens in the world, with sound and captions, without affecting determinism. New in v0.11.0 as a preview.
- [Tile maps from a sprite sheet](tile-maps.md): Draw a tile map from a sprite sheet with world::draw_tile_sprites, including autotiling that picks each tile frame from its neighbours.
- [Isometric and hex maps](iso-and-hex-maps.md): Isometric and hexagonal tile maps: drawing, picking tiles, depth sorting, hex paths, movement range and line of sight, and importing both from Tiled.
- [Achievements and high scores](achievements.md): How a game declares achievements and high-score tables, reports them from tick, shows them in draw_with, and where the device keeps the record.
- [Leaderboards and friends](leaderboards-and-friends.md): Send a game's scores and achievements to Game Center or Google Play Games, open the platform's screens, list friends' scores, and what to add to the manifest. New, and not tried with a real player yet.
- [Daily runs, saved profiles and fresh sessions](daily-runs-and-profiles.md): How a game starts each session from a launch context (local date, device capabilities, entry point and a saved profile): LAUNCH_CONTEXT, init_launched, profiles, end_session and restarts.
- [Saves](saves.md): How a game saves its state to named slots and loads it back so it plays on identically: SaveGame, slot names, where files live, state versions and migrations, errors, conflicts and optional cloud sync.
- [AI in a game](ai-in-a-game.md): Keep a guard or other agent as a deterministic state machine with a blackboard in your game state, using linterna::ai, with a note on behaviour trees and utility scoring.
- [The rest of the engine](rest-of-the-engine.md): A map of the engine crates a game reaches through linterna (world, physics, scene, locale, game, nav, ai, ui, audio, skel, the 3D modules and more), what each added in the latest version, and the fixed-point numbers.
- [Selling things and host services](selling-things.md): Sell unlocks, consumables and subscriptions from a game, with restore, refunds and a ready-made shop, and ask any other host service for answers that replays record. On the App Store and, not yet tried, Google Play.
- [Small helpers](small-helpers.md): A list of small utilities that save a few lines in a game: config range checks, button edges, draw ids, camera options, session edits in tests and tile map helpers.
- [A game in its own repository](own-repository.md): How to keep a game outside the engine checkout: cargo xtask new --path makes a standalone crate that depends on the engine by path, and the app, web and devtools crates support a larger layout.
- [Normal maps and shadows](normal-maps-and-shadows.md): Give sprites relief that lights shade with normal maps, and make lights cast shadows from occluders and tile maps.
- [Skeletal animation](skeletal-animation.md): Import Spine or DragonBones skeletons with cargo xtask assets, then play, blend and draw them with Skeleton, tracks and DrawItem::Mesh.
- [Screen readers](screen-readers.md): Make a game's menus, dialogs and board pieces readable by VoiceOver, TalkBack, Narrator, NVDA, Orca and browser screen readers, with widget roles and names, focusable elements and spoken announcements.
- [Touch modes](touch-modes.md): Choose what fingers do with const TOUCH: TouchMode (Controls, DualControls, Pinball, Pointer, PointerAndPinch or Fingers), what each mode presses on iPhone, iPad and Android, and what the browser does.
- [Tilt, shake and haptics](motion-and-haptics.md): Read how a phone is held and moved with const MOTION and Inputs::motion, steer with Tilt, spot a shake with Shake, and play named taps with ctx.haptic: what each platform needs, and which devices it has been tried on.
- [Eyes and face](face-and-eyes.md): Play with the eyes, blinks and the head: const FACE and Inputs::face, GazeAim to turn a gaze into a place on the screen, Blinks for blinks and winks, the camera text an iPhone needs, privacy, and which devices it has been tried on.
- [Online play](online-play.md): Two to four players over the internet with rollback netplay: the Netplay declaration and online_config, linterna online and linterna netplay-server, browser play, headless matches, relays, trust and limits.
- [Design by goals](design-by-goals.md): State what play should feel like as numbers in a goals file, then let bots with human skill profiles measure it or tune config values toward it: Bot, profiles, linterna goals evaluate, tune, reproduce and query, reports, remote hosts and limits.
- [Procedural levels from room templates](room-templates.md): Build a level from rooms you draw by hand: Tiled room templates with doors, a JSON recipe, world::rooms generate with a seed, the movement check, variants, decoration, and linterna rooms generate, sweep and bench.
- [Mods and content packs](mods-and-content-packs.md): Let players change your game with data: content packs (a folder or one .lpak file with a manifest), the ContentSet a game reads, and sandboxed WebAssembly mods with fuel limits and a declared API. Includes what is not wired yet.
- [Profiling and the developer console](profiling-and-console.md): Find a slow part of tick or draw with ctx.scope and out.scope, read it in the F4 profiler view or a Chrome trace, and inspect a running game from the Backquote developer console.
- [Tune a running game](tuning-a-running-game.md): Change a game's config by hand while it runs: press F7 for a panel of sliders, drag, undo and press Done to write the config file. What a game needs for it, and how an agent makes the panel.
- [Moment links, rewind and branch](moments-and-rewind.md): Share an exact tick of a recorded run as a URL (moment links, the format and its limits), and rewind a running game with F6, branch a new future and see the old one as a ghost with Game::ghost.
- [From a bug report to a failing test](bug-report-to-test.md): Press F9 to save a bug report, turn its bundle.json into a regression test with cargo xtask repro (optionally with --expect), do the same with the agent repro command, and use linterna::repro in code.
- [Asking questions of a replay](replay-queries.md): The agent query command: ask a saved replay where a value stayed put, every tick it changed, when a condition held, which events fired, values at chosen ticks and the probes a game publishes, with every field, answer and limit.
- [Branching a replay](branching-a-replay.md): The agent branch command and linterna game-branch: re-run a replay beside a copy with a changed config or replaced inputs, find the first tick the two futures part, and read the state differences, with every option and limit.
