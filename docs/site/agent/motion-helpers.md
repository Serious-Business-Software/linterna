---
title: "Motion helpers for game code"
weight: 50
description: "Easing curves and tweens, the deterministic camera (follow, zoom, shake, bounds) and frame-by-frame clips that a game uses to move things without breaking replays."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers the small motion helpers a game uses in its own code: easing and tweens, the camera, and animation clips. They are integer-only like the rest of the simulation, so a game that uses them in `tick` keeps its hashes and replays. They are here because an agent that reads a game's state sees their results (a camera's view, a clip's frame) as plain numbers.

## Easing and tweens

`linterna::fixed::Ease` names the curves: `Linear`, `InQuad`, `OutQuad`, `InOutQuad`, `InCubic`, `OutCubic`, `InOutCubic` and `OutBack`. `fixed::ease(Ease, t)` shapes an `Fx` progress value in `0..=1` (a `t` outside that range is clamped). The quadratic and cubic families support ease-in, ease-out and both together, and every curve keeps its end points. `Ease::OutBack` can overshoot 1 between them.

A `linterna::fixed::Tween` (`from`, `to`, `start_tick`, `duration_ticks`, `ease`) samples a transition between two fixed-point values: `Tween::value_at(tick)` gives `from` before the start and `to` once it is done, and `Tween::done(tick)` checks completion. A zero-duration tween jumps on its start tick.

## The camera

`linterna::game::Camera` produces the `View` a game returns for drawing. It is built with `Camera::new(center, half_height)`.

- Call `follow(target)` to set the position to follow, `tick(tick)` once per simulation tick, and `view()` when drawing.
- `set_follow(deadzone, rate)` sets the deadzone (half extents in world units) and the fraction of the excess distance covered each tick (0 to 1; the default is one quarter).
- `set_zoom(half_height, duration_ticks, ease)` eases the half-height from where it is now.
- `set_shake(seed, amplitude, decay)` configures a replayable shake, and `add_trauma(amount)` (0 to 1) starts it.
- For a bounded view, pass opposite world corners to `set_bounds` and the render size in pixels to `set_viewport` (16:9, 1280 by 720, by default). Bounds smaller than the view shrink the half-height to fit unless `set_keep_half_height(true)` is set.
- A camera saves and loads with serde and has `hash_into`, which writes every field, so a game can keep one in its state and hash it like the rest.

```rust
use linterna::fixed::{Ease, Fx, Tween, Vec2Fx, WorldPos, ease};
use linterna::game::Camera;

// Half way along an ease-out curve is further than half way.
let eased = ease(Ease::OutCubic, Fx::ratio(1, 2));

// Slide a value from 0 to 100 over 60 ticks, starting at tick 10.
let slide = Tween {
    from: Fx::from_int(0),
    to: Fx::from_int(100),
    start_tick: 10,
    duration_ticks: 60,
    ease: Ease::OutQuad,
};
let at_tick_40 = slide.value_at(40);
let finished = slide.done(70);

// A camera that follows with a small deadzone, zooms in and shakes.
let mut camera = Camera::new(WorldPos::default(), Fx::from_int(8));
camera.set_follow(Vec2Fx::new(Fx::from_int(2), Fx::from_int(1)), Fx::ratio(1, 4));
camera.set_zoom(Fx::from_int(6), 30, Ease::InOutQuad);
camera.set_shake(7, Fx::from_int(1), Fx::ratio(1, 16));
camera.add_trauma(Fx::ratio(1, 2));
camera.follow(WorldPos::default());
camera.tick(1);
let view = camera.view();
```

## Animation clips

`linterna::game::Clip::new(frames, ticks_per_frame, playback)` builds an animation from a list of `SpriteId` values and a frame duration in ticks. It returns `None` for an empty list or a duration of zero.

- `frame_at(elapsed_ticks)` chooses a sprite, and `sprite_frame_at` also gives the atlas frame to draw. Compare consecutive ticks with `frame_index_changed(previous, now)` to trigger events on zero-based frame indices.
- `Playback::Once` holds the last frame and `finished` reports completion after its full duration. `Loop` wraps and `PingPong` reverses without repeating either end.
- `Clip::from_millis` and `Clip::from_frames` build clips whose frames have their own durations.

In `assets.json`, an optional `clips` object maps clip names to `frames` (an ordered list of image names that appear in `images`), `ticks_per_frame` (above zero), and `playback` (`loop`, `once`, or `ping_pong`). A clip named `walk` gets a `sprites::clip_walk()` constructor when you run `cargo xtask assets <game>`. Each frame selects a named image. A clip can also come from the tags of an Aseprite file: each tag becomes a `clip_<image>_<tag>(tick_rate)` constructor whose frame durations are in milliseconds. To play a strip inside a single image, use the atlas frame index on the sprite draw item.
