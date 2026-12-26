# Phone input contract: motion, fingers and haptics

## Purpose and scope

A Linterna game on a phone should be able to use what the phone has. Today a game gets one finger as the mouse, two fingers as the wheel, or fixed on-screen controls, and it can ask for one plain buzz. This contract adds three things, each off until a game asks for it:

1. **Motion.** How the phone is held, how far it turned and how hard it was moved, each tick.
2. **Fingers.** Where up to five fingers are on the screen, each tick.
3. **Haptics.** A short list of named taps that feel right on each device.

Reviewed once on 2026-12-25 by an adversarial reviewer, who found two blockers and eight major problems; this version answers each one, and the second review approved it.

It covers iPhone, iPad, Android and a phone's browser. The face was added later the same day, at the owner's request (see [Face](#gameface)). Outside it: the microphone, other uses of the camera, location, step counter, Apple Pencil pressure and tilt, Core Haptics files, and carrying motion or fingers in online play. Each can be added later without changing what is here.

## Rules

1. **A game reads only recorded inputs.** Motion and fingers are fields of `Inputs`, whole numbers rounded by the host. `tick` never reads a sensor. A replay, and a rewind hold them, and a run with them verifies like any other. A moment link holds them too, but turning changes on nearly every tick, so a link has room for only about eight seconds of play with motion; for longer, share the replay file.
2. **Old recordings do not change.** Both fields are left out of the JSON when they are empty, so a recording of a game that uses neither is byte for byte what it was. The replay and save versions stay as they are. An older engine that opens a recording with one of the new fields refuses it as an unknown field.
3. **Nothing runs unless the game asks.** With `Game::MOTION` false, no host starts a sensor or asks for permission. With any other touch mode, `fingers` is empty.
4. **No sensor is a normal case.** `Inputs::motion` is `None` on a desktop, in a headless run, before the player gives permission, after they refuse, and while the app is in the background. A game must be playable without it, and the documentation says so.
5. **Screen axes.** Every vector is x to the right, y up and z out of the screen towards the player, as the player sees the game. The host turns the device's axes to match when the screen is rotated, including a half turn.
6. **Haptics are output.** They travel as events, like `Rumble`, so they never change a state or a hash.
7. **Every ability is neutral, and each platform is a module.** What a game sees is a type in `game` that says what the player did, in units any device could report, and names no company, framework or sensor. A platform's own calls stay in its native crate (`ios_native`, `android_native`, `web`), plain code in `runtime::input` turns its readings into one neutral reading, and one sampler shared by every platform turns those into what a tick records. A new platform then adds a module and changes no game and no recording. Hands, breath, room scans and whatever comes next follow the same shape.

## Contract seam

### `game::motion`

```rust
/// How the phone is held and moved, for one tick.
struct Motion {
    /// The way down, 64 to one g: `[0, -64, 0]` is upright, `[0, 0, -64]` is flat on a table facing up.
    down: [i8; 3],
    /// How far the phone turned since the last tick about each axis, in hundredths of a degree, right-handed.
    turned: [i16; 3],
    /// How hard the phone is being moved, in any direction, without gravity, 16 to one g.
    push: u8,
}
```

- `Inputs::motion: Option<Motion>`, omitted when `None`. `Game::MOTION: bool`, false by default, passed on by `Shell`.
- `turned` is a sum, not a sample. A host adds up every sensor reading since the last tick and keeps the part too small to report, so slow turning is not lost and aiming does not depend on the frame rate. It stops at 327.67 degrees either way, and `push` at 15.9 g. When one frame runs several ticks the first gets all of it, as with the mouse wheel, and the rest get zero. `down` and `push` repeat. Turning is thrown away, not saved up, whenever the game is not taking input: a sheet or the console is open, a rewind is being scrubbed, focus is lost, the app comes back, or a session starts. `clear_controls` drops wheel travel for the same reason.
- `push` is a strength with no direction, because Android, iPhones and browsers do not agree on its sign and no page settles it. It is enough to recognise a shake or a jolt.
- A host changes a `down` value only when the reading is more than three quarters of a step away from it, so a phone lying still records the same value every tick. Turning slower than half a degree a second counts as still.
- `Tilt` is a helper a game keeps in its state: it remembers the way the phone was held when play began (`Tilt::center`) and gives a stick position from -1 to 1 on each axis (`Tilt::stick(motion)`), in fixed point, with a dead zone and a range in degrees. `Shake` is a helper that is true on the tick a shake is recognised, then waits. Both derive what a state needs to be saved and hashed.

### `game::input` fingers

```rust
struct Finger { pos: [i16; 2] }      // in screen space, as `Space::Screen` measures it
```

- `TouchMode::Fingers` (`TouchMode::is_pointer` is true for it, so the canvas and page-hide rules of the pointer modes apply), and `Inputs::fingers: [Option<Finger>; 5]`, omitted when all are `None`. `inputs.fingers` keeps a finger in the same place from landing to lifting, and a new finger takes the first free place.
- A finger that lands and lifts between two ticks is present for one tick. A place is empty for at least one tick before a new finger takes it, so a game sees every landing by comparing with the last tick. `Touches` is a helper that does it: `landed`, `held`, `lifted` and how far each finger moved.
- The first finger is also the pointer, as in `TouchMode::Pointer`, so `Shell` menus and `Game::ui` widgets work with it, and while it holds a widget it is left out of `fingers` until it lifts. Only the first finger can press a widget. The others always reach the game, so a game with buttons for two thumbs draws them itself and asks `Touches` whether a finger landed inside a rectangle. In this mode the pointer's release waits for the next tick, not the next frame, so a quick tap reaches a widget or the game, never both.
- A canceled touch, focus loss, the background and an opening sheet or menu empty every place, and a finger already down then stays out until it lifts. The host cannot see `Shell`'s own menus, so `Shell` keeps the places that were held when its menu closed and hides each from the game until it lifts. That mask is hashed only when it is not empty, so old recordings keep their hashes.

### `game::face`

```rust
struct Face {
    gaze: [i16; 2],   // where the eyes' lines meet the screen's plane, tenths of a millimetre from the camera
    closed: [u8; 2],  // the player's own left and right eyes, 0 to 100
    head: [i16; 3],   // tenths of a degree: up, to the player's right, leaning right
}
```

- `Inputs::face: Option<Face>`, omitted when `None`, and `Game::FACE: bool`, false by default, as for motion. Online play drops it.
- `Game::KEEP_AWAKE: bool` keeps the screen on while the game is in front. It is true by default for a game with `MOTION` or `FACE`, whose player may not touch the screen for minutes. iPhone, iPad and Android follow it; a page in a browser does not yet.
- The gaze is raw: every player's eyes are off by their own amount. `GazeAim` is a helper a game keeps in its state: it takes ticks of looking at known places and gives a place on the screen, in whole numbers, so a replay calibrates exactly as the player did. `Blinks` tells blinks, left winks and right winks when the eyes open, and how long they were shut.
- `runtime::input::FaceSampler` is the shared part: it takes a `FaceReading` in the phone's own axes, turns it with the screen, steadies it, holds the gaze through a blink and forgets a face unseen for 0.3 seconds.
- Only iPhone and iPad fill it today, through ARKit in `ios_native::face`. The text for the permission is `camera` under `[package.metadata.linterna]`. Pictures never leave ARKit and are never recorded, but a recording does hold where the player looked, so a game says so before it shares one. Android and the browser give `None` until they have a module.

### `game::haptics`

```rust
enum Haptic { Select, Light, Medium, Heavy, Soft, Rigid, Success, Warning, Failure }
impl TickCtx { fn haptic(&mut self, haptic: Haptic); }
```

- iPhone uses the matching UIKit generator. Android uses `VibrationEffect` predefined effects from API 29, and a timed vibration on API 26 to 28 (the engine's `minSdk` is 26) and where a device has none. A browser uses `navigator.vibrate` where it exists (Android only). iPads and desktops do nothing. A connected pad gets a short rumble instead of the phone, never both.
- At most one haptic plays a tick, the last one asked for.

## Hosts

| Host | Motion | Permission |
| --- | --- | --- |
| iPhone, iPad | `CMMotionManager` device motion in `ios_native`, polled once a frame. `turned` is the change of attitude between two polls, so a slow frame loses nothing | the plist carries `NSMotionUsageDescription`. Its text comes from `motion` under `[package.metadata.linterna]`, because the project builder cannot see the game's constants. The step checks on a device whether iOS asks the player |
| Android | gravity, gyroscope and linear acceleration sensors, in `android_native` through the Java activity. `down` is the gravity sensor negated, since Android reports the push of the table. A phone with no gyroscope often has no gravity sensor either, so there `down` is the accelerometer smoothed over a quarter of a second and `push` is the rest | none at 60 Hz |
| Browser | `deviceorientation` for `down`, because browsers disagree on the sign of `accelerationIncludingGravity`, and `devicemotion` for `turned` (`rotationRate`: alpha about x, beta about y, gamma about z, in degrees a second, times the time between events) and `push` | iPhone browsers ask the player; the player crate asks on the first `touchend`, once a page load, and only on a secure page |
| Desktop | none; in a debug build, holding Alt and moving the mouse tilts, so a game can be tried without a phone | none |

A missing gyroscope leaves `turned` at zero and still gives `down`. A missing accelerometer gives `None`.

`Capabilities::motion` and `haptic_patterns` stay false until every host reports them at launch; games use `Inputs::motion` being present, which is always right. Setting them needs the change-during-a-session input that the launch contract asks for, and is left for later.

Online play carries neither field: `netplay` drops both on every peer, so all peers agree, and a game with `NETPLAY` on sees `None`. The documentation says so.

## Steps

Each is one gated commit of at most 300 changed engine lines, with a test that fails before it.

| Step | What |
| --- | --- |
| PH-1 | `Motion`, `Finger`, `Inputs::motion`, `Inputs::fingers`, `Game::MOTION`; recorded, copied by `Inputs::clamped`, dropped by `netplay` |
| PH-2 | `Tilt`, `Shake` |
| PH-3 | `runtime::input::MotionSampler`: axes for each screen rotation, rounding, the sum of turning and when it is dropped; wired into the runner with the desktop stand-in |
| PH-4 | iPhone and iPad sensor and the plist text |
| PH-5 | Android sensor |
| PH-6 | Browser sensor and permission |
| PH-7 | `Touches` and the finger places as plain code |
| PH-8 | `TouchMode::Fingers` in the phone runner, with widgets, sheets and `Shell` |
| PH-9 | `TouchMode::Fingers` in the browser |
| PH-10 | `Haptic`, on iPhone and pads |
| PH-11 | `Haptic` on Android and in the browser, whose player sends no rumble to a device today |
| PH-12 | A sample game that uses all three, the documentation pages and the version |

PH-1 comes first. PH-3 comes before PH-4 to PH-6, and PH-7 before PH-8 and PH-9. PH-10 needs only `develop`.

PH-1 adds both fields at once because existing tests in `netplay` and `runtime` name every field of `Inputs`, so each new field means editing them. The edit adds the two empty fields and changes no assertion, and the gate needs `--allow-protected-edits` for each file.

## How it is checked

- `MotionSampler`, `Tilt`, `Shake`, `Touches` and the finger slots are plain code with tests: all four screen rotations, still phones, slow turning, several ticks in a frame, no tick in a frame, and readings that are not numbers.
- A recorded run with motion and fingers verifies, rewinds, and forks, and a five second one survives a moment link.
- The iOS and Android code is built for its target. A simulator has no motion sensor, so the sensor itself, its signs and how it feels are checked by the owner on an iPhone and, if there is one, an Android phone, with the sample, which draws an arrow for down and shows the numbers. The release notes say what has not been tried on a device.
