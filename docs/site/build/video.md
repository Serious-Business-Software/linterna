---
title: "Video"
weight: 185
description: "Play Ogg Theora clips as cutscenes, menu loops and screens in the world, with sound and captions, without affecting determinism. New in v0.11.0 as a preview."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers video, new in v0.11.0 as a preview: the desktop sample has been watched and heard, the web and phone builds have not.

A game plays short Ogg video clips (Theora picture, Vorbis sound) as cutscenes, menu loops or screens in the world. Put the clips in `crates/<game>/videos/`, list them under `"videos"` in `assets.json` and run `cargo xtask assets <game>`, which writes `src/videos.rs` with a `VideoId` per clip and the `VideoSet`:

```json,fragment
"videos": { "intro": { "path": "intro.ogv", "captions": "intro.json", "bus": "music", "license": "CC0-1.0" } }
```

Return that set from `Game::videos`, start and stop clips from `tick` with `TickCtx::video` (`Play`, `Pause`, `Resume`, `Stop`, `Seek`, `Volume`), and draw one with `DrawItem::Video`, giving the frame from `ClipMeta::playhead` for the current tick. The game owns the timeline: it records the tick it started a clip and knows when it ends (`ClipMeta::ticks`), so replays, seeks and captures agree. Events emitted during `tick` apply at `ctx.tick() + 1`.

`Play::video_dir` names the folder to read the clips from; `LINTERNA_VIDEO_DIR`, a `videos` folder beside the program and `videos/` in the current folder are tried after it. `Play::captions(true)` shows the clip's cues with the sound captions. The shell hides video cues while its pause or settings menu is open. `crates/samples/src/video_demo.rs` is a complete example (`cargo run -p samples --bin video_demo`). Web: the browser player decodes on its one thread and fetches clips as it plays, so keep them short and small. Windows has no packaging step for clips yet, so ship the `videos` folder beside the program.

In a `Shell`, clips need nothing extra: they pause under the pause menu and resume with play (a clip the game had paused stays paused), and they stop on quitting to the title or when the run ends.
