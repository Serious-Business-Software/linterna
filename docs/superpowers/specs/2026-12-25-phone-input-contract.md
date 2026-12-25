# Phone input contract: motion, fingers and haptics

## Purpose and scope

A Linterna game on a phone should be able to use what the phone has. Today a game gets one finger as the mouse, two fingers as the wheel, or fixed on-screen controls, and it can ask for one plain buzz. This contract adds three things, each off until a game asks for it:

1. **Motion.** How the phone is held, how far it turned and how hard it was moved, each tick.
2. **Fingers.** Where up to five fingers are on the screen, each tick.
3. **Haptics.** A short list of named taps that feel right on each device.

It covers iPhone, iPad, Android and a phone's browser. Outside it: the microphone, camera, location, step counter, Apple Pencil pressure and tilt, Core Haptics files, and carrying motion or fingers in online play. Each can be added later without changing what is here.

## Rules

1. **A game reads only recorded inputs.** Motion and fingers are fields of `Inputs`, whole numbers rounded by the host. `tick` never reads a sensor. A replay, a rewind and a moment link hold them, and a run with them verifies like any other.
2. **Old recordings do not change.** Both fields are left out of the JSON when they are empty, so a recording of a game that uses neither is byte for byte what it was. The replay and save versions stay as they are. An older engine that opens a recording with one of the new fields refuses it as an unknown field.
3. **Nothing runs unless the game asks.** With `Game::MOTION` false, no host starts a sensor or asks for permission. With any other touch mode, `fingers` is empty.
4. **No sensor is a normal case.** `Inputs::motion` is `None` on a desktop, in a headless run, before the player gives permission, after they refuse, and while the app is in the background. A game must be playable without it, and the documentation says so.
5. **Screen axes.** Every vector is x to the right, y up and z out of the screen towards the player, as the player sees the game. The host turns the device's axes to match when the screen is rotated, including a half turn.
6. **Haptics are output.** They travel as events, like `Rumble`, so they never change a state or a hash.

## Contract seam

### `game::motion`

```rust
/// How the phone is held and moved, for one tick.
struct Motion {
    /// The way down, 64 to one g: `[0, -64, 0]` is upright, `[0, 0, -64]` is flat on a table facing up.
    down: [i8; 3],
    /// How far the phone turned since the last tick about each axis, in hundredths of a degree, right-handed.
    turned: [i16; 3],
    /// How hard the phone is being moved, without gravity, 16 to one g.
    push: [i8; 3],
}
```

- `Inputs::motion: Option<Motion>`, omitted when `None`. `Game::MOTION: bool`, false by default, passed on by `Shell`.
- `turned` is a sum, not a sample. A host adds up every sensor reading since the last tick and keeps the part too small to report, so slow turning is not lost and aiming does not depend on the frame rate. When one frame runs several ticks the first gets all of it, as with the mouse wheel, and the rest get zero. `down` and `push` repeat.
- A host changes a `down` value only when the reading is more than three quarters of a step away from it, so a phone lying still records the same value every tick. Turning slower than half a degree a second counts as still.
- `Tilt` is a helper a game keeps in its state: it remembers the way the phone was held when play began (`Tilt::center`) and gives a stick position from -1 to 1 on each axis (`Tilt::stick(motion)`), in fixed point, with a dead zone and a range in degrees. `Shake` is a helper that is true on the tick a shake is recognised, then waits. Both derive what a state needs to be saved and hashed.

### `game::input` fingers

```rust
struct Finger { pos: [i16; 2] }      // in screen space, as `Space::Screen` measures it
```

- `TouchMode::Fingers`, and `Inputs::fingers: [Option<Finger>; 5]`, omitted when all are `None`. `inputs.fingers` keeps a finger in the same place from landing to lifting, and a new finger takes the first free place.
- A finger that lands and lifts between two ticks is present for one tick. A place is empty for at least one tick before a new finger takes it, so a game sees every landing by comparing with the last tick. `Touches` is a helper that does it: `landed`, `held`, `lifted` and how far each finger moved.
- The first finger is also the pointer, as in `TouchMode::Pointer`, so `Shell` menus and `Game::ui` widgets work. A finger that lands on a widget is not in `fingers`.
- A canceled touch, focus loss and the background empty every place.

### `game::haptics`

```rust
enum Haptic { Select, Light, Medium, Heavy, Soft, Rigid, Success, Warning, Failure }
impl TickCtx { fn haptic(&mut self, haptic: Haptic); }
```

- iPhone uses the matching UIKit generator. Android uses `VibrationEffect` predefined effects, and a timed vibration where a device has none. A browser uses `navigator.vibrate` where it exists (Android only). iPads and desktops do nothing. A connected pad gets a short rumble instead of the phone, never both.
- At most one haptic plays a tick, the last one asked for.

## Hosts

| Host | Motion | Permission |
| --- | --- | --- |
| iPhone, iPad | `CMMotionManager` device motion, read once a frame, in `ios_native` | none asked by the system for this use; the plist carries `NSMotionUsageDescription` when `Game::MOTION` is set |
| Android | gravity, gyroscope and linear acceleration sensors, in `android_native` through the Java activity; values are negated where Android reports the push of the table and not the pull of gravity | none at 60 Hz |
| Browser | `deviceorientation` for `down`, because browsers disagree on the sign of `accelerationIncludingGravity`, and `devicemotion` for `turned` and `push` | iPhone browsers ask the player; the player crate asks on the first `touchend`, once a page load, and only on a secure page |
| Desktop | none; in a debug build, holding Alt and moving the mouse tilts, so a game can be tried without a phone | none |

A missing gyroscope leaves `turned` at zero and still gives `down`. A missing accelerometer gives `None`.

`Capabilities::motion` and `haptic_patterns` stay false until every host reports them at launch; games use `Inputs::motion` being present, which is always right. Setting them needs the change-during-a-session input that the launch contract asks for, and is left for later.

Online play carries neither field: `netplay` drops both on every peer, so all peers agree, and a game with `NETPLAY` on sees `None`. The documentation says so.

## Steps

Each is one gated commit of at most 300 changed engine lines, with a test that fails before it.

| Step | What |
| --- | --- |
| PH-1 | `Motion`, `Inputs::motion`, `Game::MOTION`, `Tilt`, `Shake`; recorded, replayed and dropped by `netplay` |
| PH-2 | `runtime::input::MotionSampler`: axes for each screen rotation, rounding, the sum of turning; wired into the runner with the desktop stand-in |
| PH-3 | iPhone and iPad sensor |
| PH-4 | Android sensor |
| PH-5 | Browser sensor and permission |
| PH-6 | `TouchMode::Fingers`, `Finger`, `Touches`, on phones and in the browser |
| PH-7 | `Haptic` on every host |
| PH-8 | A sample game that uses all three, the documentation pages and the version |

PH-1 comes first, PH-2 before PH-3 to PH-5, and PH-6 and PH-7 stand alone.

## How it is checked

- `MotionSampler`, `Tilt`, `Shake`, `Touches` and the finger slots are plain code with tests: all four screen rotations, still phones, slow turning, several ticks in a frame, no tick in a frame, and readings that are not numbers.
- A recorded run with motion and fingers verifies, rewinds, forks and survives a moment link.
- The iOS and Android code is built for its target. A simulator has no motion sensor, so the sensor itself, its signs and how it feels are checked by the owner on a phone with the sample, which draws an arrow for down. The release notes say what has not been tried on a device.
