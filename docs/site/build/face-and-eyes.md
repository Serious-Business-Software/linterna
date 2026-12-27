---
title: "Eyes and face"
weight: 317
description: "Play with the eyes, blinks and the head: const FACE and Inputs::face, GazeAim to turn a gaze into a place on the screen, Blinks for blinks and winks, the camera text an iPhone needs, privacy, and which devices it has been tried on."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers playing with the player's eyes and head, read by the front camera of an iPhone or iPad that has Apple's face tracking.

It has been tried on one iPhone 17 Pro, where the gaze, blinks and head worked in a test app and in a game. No other iPhone and no iPad has been tried. Android and the browser do not have it yet, and the simulator has no face to see.

## Read the face

A game asks with `const FACE: bool = true` and reads `inputs.face` in `tick`. It is recorded like every other input, so a replay plays back exactly.

`inputs.face` is an `Option<Face>`, and `None` is normal: on a device without a face camera, before the player gives permission or after they refuse, when no face is in view, in the background, and in online play. **A game must be playable without it**, with a finger, a stick or keys.

| Field of `Face` | What it is |
|---|---|
| `gaze: [i16; 2]` | where the eyes' lines meet the plane of the screen, in tenths of a millimetre from the camera, x to the right and y up. Steady but not true: see below |
| `closed: [u8; 2]` | how closed the player's own left and right eyes are, 0 to 100 |
| `head: [i16; 3]` | how the head is turned, in tenths of a degree from facing the screen: up, to the player's right, and leaning to the player's right |

The axes are the player's, whichever way round the screen is.

## Find where the player looks

Every player's eyes are off by their own amount, so the raw gaze is no place on the screen. Two helpers in the prelude do the rest. Keep them in the game's state, and hash them with it.

- `GazeAim` learns from looks at known places. Show a dot, call `add(face, place)` on each tick the player looks at it, and move on to the next. The places have to be spread both across and up the screen; nine, in the corners, along the edges and in the middle, worked well. After that `ready()` is true, and `point(face)` gives a place in screen space, which can be outside the screen. The sums are whole numbers and part of the state, so a replay calibrates as the player did.
- `Blinks` tells blinks from winks. `step(inputs.face)` gives a `Blink` on the tick the eyes open again, with which eyes were shut (`Eyes::Both`, `Left` or `Right`, the player's own) and for how many ticks. A blink nobody meant lasts about a fifth of a second, so ask for a longer one before the game acts on it. `closed_ticks()` says how long the eyes have been shut so far.

```rust
use linterna::prelude::*;

/// Where the dot stands, in screen space, while the game learns the player's eyes.
const DOTS: [[i16; 2]; 5] = [[640, 360], [100, 100], [1180, 100], [100, 620], [1180, 620]];
/// How long each dot stays, and how much of that the eyes need to get there.
const DOT_TICKS: u32 = 90;
const SETTLE_TICKS: u32 = 30;

#[derive(Clone, Default, serde::Serialize)]
struct State {
    aim: GazeAim,
    blinks: Blinks,
    learned: u32,
    looking_at: [i16; 2],
    shots: u32,
}

fn tick(state: &mut State, inputs: &Inputs) {
    let blink = state.blinks.step(inputs.face);
    let Some(face) = inputs.face else { return };
    if let Some(dot) = DOTS.get((state.learned / DOT_TICKS) as usize) {
        if state.learned % DOT_TICKS >= SETTLE_TICKS {
            state.aim.add(face, *dot);
        }
        state.learned += 1;
        return;
    }
    if let Some(place) = state.aim.point(face) {
        state.looking_at = place;
    }
    // Both eyes shut for a third of a second or more, on purpose.
    if blink.is_some_and(|b| b.eyes == Eyes::Both && b.ticks >= 20) {
        state.shots += 1;
    }
}

fn hash(state: &State, h: &mut StateHasher) {
    h.write(&state.aim);
    h.write(&state.blinks);
    h.write(&state.learned);
    h.write(&state.looking_at);
    h.write(&state.shots);
}
```

The engine steadies the gaze, holds it through a blink, and forgets a face it has not seen for 0.3 seconds. Give the player a way to calibrate again: the fit is for the way they held the phone at the time.

## What the app needs

Say why the game uses the camera, in the game's `Cargo.toml`. The text becomes `NSCameraUsageDescription`, which iOS shows when it asks the player. An Xcode project made before you add it must be generated again with `cargo xtask ios <package> --xcode`.

```toml
[package.metadata.linterna]
camera = "Look at the screen to aim."
```

A game with `FACE` or `MOTION` keeps the phone's screen on while it is in front, since its player may not touch it for minutes. `const KEEP_AWAKE: bool = false` turns that off, and `true` turns it on for any other game. It works on iPhone, iPad and Android, not in the browser.

## Privacy

The camera's pictures stay inside Apple's framework: the engine reads only where the eyes and head are, and never keeps or records a picture. A recording does hold where the player looked and when they blinked, so tell the player before the game shares a replay or a bug report. The camera starts only for a game that sets `FACE`, and stops in the background. Apple has its own rules for apps that use face data, so read them before you submit one.

## Limits

- Online play leaves the face out, so a game sees `None` there.
- An older engine refuses a recording that has a face.
- There is no pretend face on a desktop. In a test, fill `Inputs::face` yourself.
