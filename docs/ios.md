# Linterna on iPhone and iPad

This is what it takes to run a Linterna game on iOS, found by getting Wickwood running in the iOS simulator (steps F-140 to F-148). Short version: the engine builds for iOS unchanged, and one small native crate, `crates/ios_native`, adds game controllers, the audio session and hardware keyboards. Wickwood draws through Metal, plays with on-screen touch controls, survives being sent to the background, and runs on iPhone and iPad simulators. What is left for a shippable app is device testing, safe areas for the world view, touch-aware prompts in games, an icon and launch screen, and signing.

## What works

- **Building.** Every crate (winit 0.30, wgpu 30 on Metal, cpal 0.18, gilrs 0.11) compiles for `aarch64-apple-ios-sim` and `aarch64-apple-ios` unchanged. No Swift or Objective-C was added; the Objective-C calls go through the `objc2` crates in `crates/ios_native` (see below).
- **Rendering.** wgpu picks the Metal backend (`Apple iOS simulator GPU (Metal)`), `Bgra8UnormSrgb`, Fifo present mode. The game draws at native resolution (2622 by 1206 pixels on an iPhone 17 Pro, scale 3). Two fixes were needed (F-140): the simulator's adapter is just below wgpu's default limits (15 inter-stage shader variables, not 16), so the device now asks for limits the adapter can meet; and the runner no longer asks for a 1280 by 720 window on iOS, which there resizes the view.
- **Screen space and aspect ratios.** The world view widens or heightens with the screen, as on desktop. Screen-space items (HUD, touch controls) are letterboxed to 16:9, so on an iPhone in landscape they sit inside two 239 pixel side bars, which also keeps them clear of the Dynamic Island. On an iPad (about 1.44:1) the bars are above and below.
- **Touch (F-141).** `runtime::input::TouchPad` turns fingers into player one's default keys: a floating stick on the left half (A, D, W, S), Action on the rest of the right half (J) and Start at the top middle (Space). Because they are ordinary key presses, every game, binding, recording and replay works with no change. They are drawn as screen-space circles, shown from the start on iOS and after the first touch elsewhere. Multi-touch works (run and jump at once). In the simulator a held tap started Wickwood, the stick ran right, and running with Action held jumped and collected an ember.
- **Lifecycle.** iOS sends `suspended` when the app goes to the background; the runner then stops ticking and drawing (Metal may not draw in the background) and lifts every finger. On return it resumes where it left off; the tick clock's catch-up cap stops a burst of ticks. Tested with the Home button and relaunch: same process, same game state.
- **Window chrome.** Landscape only, status bar and home indicator hidden, screen edges deferred to the game so a swipe near an edge needs a second swipe to leave.
- **Audio.** cpal opens a CoreAudio RemoteIO output stream (48 kHz stereo) and the logs show it starting; a touch unlocks the player as a key press does on desktop. Whether the music is audible was not checked headlessly. In the simulator the sound goes to the Mac's own output.
- **Game controllers (F-144, F-145).** gilrs has no iOS backend, so `ios_native::pads` polls Apple's GameController framework (`GCController.controllers`, extended gamepad profile) once a frame, and `runtime::input::desktop::SnapshotPads` turns each poll into the same `PadInput` reports gilrs gives (connect, disconnect, buttons, sticks, triggers) through the existing `DesktopBackend::with_pads` seam. Games need no change. Layout: A South, B East, X West, Y North, Menu Start, Options Select, shoulders as bumpers, a trigger counts as pressed past half way, sticks up positive. The first button press hides the touch controls. `LINTERNA_VIRTUAL_PAD=1` in the launch environment (`SIMCTL_CHILD_LINTERNA_VIRTUAL_PAD=1` through simctl) shows Apple's on-screen `GCVirtualController` with a stick, A and B, which connects as an ordinary extended gamepad.
- **Audio session (F-146, F-147).** The app sets the **Ambient** category at start and activates it. Ambient is the standard choice for a game whose sound is not the point of the app: the Ring/Silent switch and the screen lock silence it, and it mixes with the player's own music instead of stopping it. It does not duck other audio (ducking is for short spoken prompts). While another app's audio plays (`secondaryAudioShouldBeSilencedHint` and its notification), game music is silenced and effects keep playing; the music's volume setting is kept and given back. Interruptions (calls, Siri, alarms), route changes and media services resets are queued from `AVAudioSession` notifications and run through the tested `audio::SessionPolicy`: the output stream restarts when an interruption ends (or on return to the foreground if no end report comes), when the output moves (new device, old device gone, configuration change), and after a media reset the session is set up again first. `DesktopBackend::restart` keeps the mixer, so voices and volumes carry over. cpal 0.18 already resumes its own unit after an interruption that carries the resume hint; the restart covers the other cases. A game that wants `playback` (sound even with the silent switch on) would need a setting; none does today.
- **Hardware keyboards (F-148).** winit's iOS view gives typed text but no key presses or releases, so `ios_native::keyboard` polls `GCKeyboard.coalescedKeyboard` for the 85 USB HID usages that have engine keys, and `runtime::input::HidKeys` turns each poll into key presses and releases. Keys are released when the app goes to the background.
- **Packaging (F-142).** `cargo xtask ios <package>` builds the package's binary, writes `dist/ios/simulator/<Name>.app` with an Info.plist (landscape, full screen, iPhone and iPad, empty launch screen, iOS 16 or later, bundle id `dev.seriousbusiness.<Name>` since F-150), signs it ad hoc, and with `--run <udid>` installs and launches it. `--target device` builds an unsigned device bundle (it compiles and links).

## What does not work yet

- **Checks that need a device.** The simulator cannot press a virtual controller's buttons from the command line, attach a real controller, type on a hardware keyboard, produce a call or Siri interruption, flip the silent switch or change the audio route. What was verified there: the virtual controller connects and the framework's connect notifications arrive, the audio session configures without error and other apps' audio is checked at start and on every return, and the game still starts and runs. The mappings behind them are unit-tested. A real device (or simulator input access for the agent) should confirm: buttons and sticks from an MFi, Xbox or PlayStation pad, connect and disconnect mid-game, an iPad keyboard, music under a phone call coming back, headphones unplugged mid-game, the silent switch muting the game, and the player's own music playing alongside with game music silenced.
- **Safe areas for the world.** Left for now, as not cheap to do well. The HUD and touch controls are already safe on phones (the 16:9 letterbox keeps them inside the side bars, clear of the Dynamic Island), but the world view runs under the Dynamic Island and the home indicator. That suits a background. If a game needs its camera to keep the player clear, the insets are available from winit's `Window::safe_area` and would need a way into the game's view (a camera margin or a setting), which is engine API work rather than iOS glue.
- **Games written for keyboards.** Wickwood's title says "Press Space or Enter" and lists keys; a touch build needs different words, for example from a `TouchPad::is_shown` flag passed to the game as a setting. Its backgrounds are 256 pixels tall, so on an iPad the sky ends and the clear colour shows above it.
- **Quick taps.** Keys are sampled once per frame, so a tap shorter than a frame (about 16 ms) can be missed. Real taps are longer, but a short latch would make it certain.
- **iPad windowing.** On iPadOS 26 a landscape-only app opened on an iPad held upright shows in a landscape window inside the portrait screen until the iPad is turned. `UIRequiresFullScreen` is deprecated there; a shipping build should support resizable windows, which the engine already handles because it redraws on every resize.
- **Quick key taps.** Polled pads and keyboards are sampled once per frame, like the touch controls.
- **Config files and bug reports.** Desktop games read a live config file from the source folder; on iOS that folder does not exist, so Wickwood skips it there (F-142). F9 bug reports need a keyboard and a writable folder (the app's Documents folder).

## Run on an iPhone or iPad from Xcode

1. Open `ios/Wickwood/Wickwood.xcodeproj` in Xcode.
2. Plug in or pair the iPhone, and pick it in the run destination menu at the top of the window.
3. Press Run.

The project signs automatically for team $(DEVELOPMENT_TEAM) (Serious Business Software LLC) with bundle id `dev.seriousbusiness.Wickwood`; the phone must be in the team's development profile, as the owner's iPhone already is. The first launch on a phone may ask to trust the developer, in Settings, General, VPN and Device Management. The project has no Swift or Objective-C: its Run Script phase (`ios/Wickwood/build-rust.sh`) builds the Rust binary with cargo for the phone or a simulator, debug or release to match the scheme, and Xcode does the rest. Rust compiler output shows in Xcode's build log, and the game's own messages in the debug console. Change the project by editing `ios/Wickwood/project.yml` and running `xcodegen` in that folder, then commit both.

The same works from the command line:

```sh
xcodebuild -project ios/Wickwood/Wickwood.xcodeproj -scheme Wickwood -destination 'generic/platform=iOS Simulator' build
xcodebuild -project ios/Wickwood/Wickwood.xcodeproj -scheme Wickwood -destination 'generic/platform=iOS' -allowProvisioningUpdates build
```

## Build and run in the simulator without Xcode

The pinned toolchain (1.95.0) needs the iOS targets once:

```sh
rustup target add --toolchain 1.95.0 aarch64-apple-ios-sim aarch64-apple-ios
```

(The `stable` toolchain on this Mac is also 1.95.0 and already has them, so `cargo +stable xtask ios ...` works today.)

Then, with a booted simulator:

```sh
xcrun simctl list devices booted                     # find the UDID
cargo xtask ios wickwood --release --run <udid>      # build, bundle, sign ad hoc, install, launch
xcrun simctl io <udid> screenshot shot.png           # a screenshot, no Simulator window needed
xcrun simctl launch --console-pty <udid> dev.seriousbusiness.Wickwood   # launch with the game's stderr attached
```

Any game crate with a binary of the same name works the same way, as long as its `main` does not need files from the source folder.

## Screenshots

In `.scratch/ios/` (not committed): `01-title-iphone.png` (first full-screen frame), `02-touch-controls.png` (title with the stick and buttons), `03-touch-run.png` (running right from the stick), `04-touch-run-jump.png` (after running and jumping, one ember collected), `05-resumed.png` (after Home and relaunch, same state), `06-xtask-release.png` (release build from `cargo xtask ios`), `07-ipad-title.png` (iPad upright, landscape window) and `08-ipad-landscape.png` (iPad turned, full screen), `09-virtual-pad.png` (Apple's virtual controller over the game), `10-audio-session-resumed.png` (after a trip to Settings and back with the audio session configured) and `11-keyboard-build.png` (the build with controllers, audio session and keyboard) and `12-xcode-build.png` (the simulator app built by the Xcode project).

## The native crate and the gate

`crates/ios_native` is the only crate that allows `unsafe` code, because every Objective-C message sent through the `objc2` framework crates is an `unsafe fn`. Its root is `#![cfg(target_os = "ios")]`, so it compiles to nothing on every other target, and `#![deny(unsafe_op_in_unsafe_fn)]`; every `unsafe` block carries a `SAFETY` comment (clippy's `undocumented_unsafe_blocks` passes). Everything in it runs on the main thread. Its dependencies, all iOS only, are `objc2` 0.6, `block2` 0.6, `objc2-foundation` 0.3, `objc2-game-controller` 0.3 (new to the lock file) and `objc2-avf-audio` 0.3 (already there through cpal); `cargo deny check` passes. `GCVirtualController` is not in the bindings (they come from the macOS headers), so it is looked up by class name.

The merge gate's static check (`xtask/src/gate/checks/static_checks.rs`) blocks it in three places, and the gate itself was not changed:

- `missing_forbid_unsafe`: every `crates/*/src/lib.rs` must contain `#![forbid(unsafe_code)]`. Needs an exemption for `crates/ios_native/src/lib.rs`.
- `missing_workspace_lints`: every member needs `[lints] workspace = true`, and the workspace lints set `unsafe_code = "forbid"`, which a member cannot loosen. `ios_native` leaves out `[lints]` on purpose; it needs an exemption by name (it could then copy the workspace's other lints into its own `[lints]` table with `unsafe_code` left out).
- `unapproved_dependencies`: `APPROVED` must gain `objc2 block2 objc2-foundation objc2-game-controller objc2-avf-audio`.

The new member also needs `--allow-new-member ios_native`, the approvals must land in the gate's base branch before a remote gate sees them, and F-145 and F-147's glue (no host-testable logic of their own) need the gate's no-test override. Host gate runs never compile the crate's contents, so iOS checks (`cargo +stable clippy --target aarch64-apple-ios-sim -p ios_native -p runtime`) stay local until a gate lane can build for iOS.

## Device builds and TestFlight

Development builds on the owner's devices work through the Xcode project above. For TestFlight and the App Store it still needs:

- An app icon (an asset catalog in the Xcode project), a real launch screen colour, build numbers that go up with each upload (`CURRENT_PROJECT_VERSION` in `project.yml`), and the privacy manifest (`PrivacyInfo.xcprivacy`). The export compliance key (`ITSAppUsesNonExemptEncryption` false) is already set.
- An App Store Connect record for `dev.seriousbusiness.Wickwood`, then Product, Archive in Xcode (a Release build from a clean `main`) and upload.
- Manual release in App Store Connect, per the owner's standing rule.

## Remaining work by area

| Area | Work | Estimate |
|---|---|---|
| Controllers | Done (F-144, F-145); test real pads on a device | half a day |
| Audio | Done (F-146, F-147); check audible output, interruptions, routes and the silent switch on a device | half a day |
| Keyboard | Done (F-148); test on an iPad | an hour |
| Gate | Approve `ios_native` (three exemptions above), ideally an iOS clippy lane | half a day |
| Touch polish | Tap latch, per-game layouts (a second button, hiding the stick), touch-aware prompts in games, translucent controls | 2 days |
| Safe areas | Pass winit's safe area to games or the camera; check every device shape | 1 day |
| Packaging | Xcode project and signing done (F-151); icon, launch screen, privacy manifest, versioning for archive and TestFlight | 1 day |
| Device testing | Real iPhone and iPad: frame times, thermal, battery, Metal limits, memory | 2 days |
| Per-game | Wickwood: touch prompts, taller backgrounds for iPad | 1 day per game |

About one and a half to two weeks of focused work for a first shippable iOS build of one game, most of it in packaging, device testing and touch polish.
