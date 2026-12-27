---
title: "Tilt, shake and haptics"
weight: 315
description: "Read how a phone is held and moved with const MOTION and Inputs::motion, steer with Tilt, spot a shake with Shake, and play named taps with ctx.haptic: what each platform needs, and which devices it has been tried on."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers the motion sensors of a phone and its named haptics. For reading several fingers, see [Touch modes](touch-modes.md#fingers). For the eyes and head, see [Eyes and face](face-and-eyes.md).

The motion sensors, the nine haptics and five fingers have been tried on one iPhone 17 Pro, with the sample below. They have not been tried on an iPad, on an Android device or in a phone's browser. The arithmetic is covered by tests, and the browser code has run in a desktop Chrome with made-up events. The Kotlin that listens to Android's sensors and plays its haptics has been compiled and never run. Try your game on a device before you rely on it: [the sample below](#check-a-real-phone) is made for that.

## Read the sensors

A game asks for motion with `const MOTION: bool = true` and reads `inputs.motion` in `tick`. Motion is recorded like every other input, so a replay plays back exactly.

`inputs.motion` is an `Option<Motion>`, and `None` is normal: on a desktop, in a headless run, before the player gives permission or after they refuse, in the background, and in online play. **A game must be playable without it**, with a stick, keys or a finger.

| Field of `Motion` | What it is |
|---|---|
| `down: [i8; 3]` | the way down, 64 to one g: `[0, -64, 0]` is a phone held upright, `[0, 0, -64]` one flat on a table facing up |
| `turned: [i16; 3]` | how far the phone turned since the last tick about each axis, in hundredths of a degree, right-handed |
| `push: u8` | how hard the phone is being moved, in any direction, without gravity, 16 to one g |

The axes are the player's, whichever way round the screen is: x to the right, y up and z out of the screen towards the player.

## Tilt and shake

Two helpers in the prelude turn the numbers into something to play with. Keep them in the game's state, and hash them with the rest.

- `Tilt` is a stick measured from the way the phone was held when play began. `stick(inputs.motion)` gives x and y from -1 to 1: x is positive with the right side down, y with the top tipped away from the player. The first reading is the middle, and `center(inputs.motion)` takes a new one, which is worth a button. `Tilt::new(dead_degrees, range_degrees)` sets the dead zone and the full tilt; the default is 3 and 25 degrees.
- `Shake` tells a shake from a knock. `step(inputs.motion)` is true on the tick a shake is recognised. `Shake::new(strength, strong_ticks, rest_ticks)` tunes it. The default, one and a half g for about a fifth of a second at 60 ticks a second, is a first guess that has not been felt on a phone.

```rust
use linterna::prelude::*;

#[derive(Clone, Default, serde::Serialize)]
struct State {
    tilt: Tilt,
    shake: Shake,
    lamps: u32,
    speed: i32,
}

fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
    // Without a sensor, or before the player allows it, the keys or a pad steer.
    let [x, _] = match inputs.motion {
        Some(_) => state.tilt.stick(inputs.motion),
        None => inputs.players[0].axis.map(|v| Fx::from_int(v.into())),
    };
    state.speed = x.mul(Fx::from_int(8)).raw() >> 16;
    if state.shake.step(inputs.motion) {
        state.lamps += 1;
        ctx.haptic(Haptic::Success);
    }
}

fn hash(state: &State, h: &mut StateHasher) {
    h.write(&state.tilt);
    h.write(&state.shake);
    h.write(&state.lamps);
    h.write(&state.speed);
}
```

In a debug build on a desktop, hold Alt and move the mouse to tilt.

## Haptics

`ctx.haptic(Haptic::Success)` asks for a tap with a meaning. There are nine: `Select`, `Light`, `Medium`, `Heavy`, `Soft`, `Rigid`, `Success`, `Warning` and `Failure`. A haptic is player one's, it is output and never state, and if a tick asks for several the last one plays.

| | What plays |
|---|---|
| A pad is connected and can rumble | a short rumble on the pad, and nothing on the phone |
| iPhone | the matching UIKit feedback |
| iPad | nothing: iPads have no haptics |
| Android 10 and later | the nearest of four built-in effects, or a timed vibration where the phone says it has no such effect |
| Android 8 and 9 | a timed vibration |
| Browser on Android (Chrome and its relatives) | a short vibration, or a pattern for `Success`, `Warning` and `Failure`, once the player has touched the page |
| Safari, and Firefox on Android | nothing on the phone |
| Desktop | nothing without a pad |

The engine cannot rumble a pad that is connected to a phone, so there the phone plays instead. `ctx.rumble(player, Rumble::new(strength_percent, duration_ms))` still asks for a plain rumble of your own. If a tick asks for both, both are sent, and on a pad the haptic replaces the rumble.

## What each platform needs

- **iPhone and iPad.** Say why the game uses motion, in the game's `Cargo.toml`. The text becomes `NSMotionUsageDescription`. Without it the engine leaves the sensors alone, says so in the log, and `inputs.motion` stays `None`. An Xcode project made before you add it must be generated again. Apple's documentation does not settle whether iOS asks the player.

```toml
[package.metadata.linterna]
motion = "Tilt the phone to steer."
```

- **Android.** No permission is needed beyond the one for vibration, which every project has. The generated activity does the work, so a project generated by an earlier engine must be generated again: until then it has no motion, and every haptic is a plain vibration.
- **Browser.** Browsers give motion only to a page served over `https` (or from `localhost`). On an iPhone the browser asks the player, and the engine makes it ask when a finger lifts. A game in another site's frame needs `<iframe allow="accelerometer; gyroscope">`, and phones do not vibrate from such a frame at all.

## Check a real phone

`samples::phone` shows the raw `down`, `turned` and `push` on the screen beside what an upright phone should read, rolls a ball with a tilt, throws sparks at a shake, draws up to five fingers with their numbers, and has a button for each haptic. It is the app the `samples` package makes:

```sh
cargo xtask ios samples --xcode --out ios-phone   # then set your team and run it from Xcode
cargo xtask android samples --run
cargo run -p samples --bin samples               # on a desktop: Alt and the mouse tilt
```

The `--out` folder must be inside the repository.

To check the axes, press Centre and watch three things in each of the two landscape positions. Upright reads close to `0, -64, 0`. Dipping the right side makes the first number of `Down` positive and rolls the ball right. A quarter turn to the left, like a steering wheel, adds about 90 to the last number of the degrees.

## Limits

- Online play carries neither motion nor fingers, so a game sees `None` and no fingers there.
- A [moment link](moments-and-rewind.md) carries only about eight seconds of play with motion, because the numbers change on almost every tick. A longer run is linked by a file name, and the page needs that file.
- An engine older than this one refuses a recording that has motion or fingers.
- A phone with no gyroscope reports no turning.
- MDN warns that Firefox and Chrome do not agree on the axes of rotation.
- On Android in split screen, a paused game that keeps its window goes on seeing the last `down` and `push`.
- `Capabilities::motion` and `Capabilities::haptic_patterns` stay false. Look at `inputs.motion` instead.
