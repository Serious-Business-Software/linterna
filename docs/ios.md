# Linterna on iPhone and iPad

This is what it takes to run a Linterna game on iOS, found by getting Wickwood running in the iOS simulator (steps F-140 to F-142). Short version: the engine already builds for iOS with no new crates and no native code. Wickwood draws through Metal, plays with on-screen touch controls, survives being sent to the background, and runs on iPhone and iPad simulators. What is left for a shippable app is mostly platform glue: game controllers, the audio session, safe areas for the world view, touch-aware prompts in games, an icon and launch screen, and signing.

## What works

- **Building.** Every crate (winit 0.30, wgpu 30 on Metal, cpal 0.18, gilrs 0.11) compiles for `aarch64-apple-ios-sim` and `aarch64-apple-ios` unchanged. No Swift, Objective-C or `unsafe` code was added.
- **Rendering.** wgpu picks the Metal backend (`Apple iOS simulator GPU (Metal)`), `Bgra8UnormSrgb`, Fifo present mode. The game draws at native resolution (2622 by 1206 pixels on an iPhone 17 Pro, scale 3). Two fixes were needed (F-140): the simulator's adapter is just below wgpu's default limits (15 inter-stage shader variables, not 16), so the device now asks for limits the adapter can meet; and the runner no longer asks for a 1280 by 720 window on iOS, which there resizes the view.
- **Screen space and aspect ratios.** The world view widens or heightens with the screen, as on desktop. Screen-space items (HUD, touch controls) are letterboxed to 16:9, so on an iPhone in landscape they sit inside two 239 pixel side bars, which also keeps them clear of the Dynamic Island. On an iPad (about 1.44:1) the bars are above and below.
- **Touch (F-141).** `runtime::input::TouchPad` turns fingers into player one's default keys: a floating stick on the left half (A, D, W, S), Action on the rest of the right half (J) and Start at the top middle (Space). Because they are ordinary key presses, every game, binding, recording and replay works with no change. They are drawn as screen-space circles, shown from the start on iOS and after the first touch elsewhere. Multi-touch works (run and jump at once). In the simulator a held tap started Wickwood, the stick ran right, and running with Action held jumped and collected an ember.
- **Lifecycle.** iOS sends `suspended` when the app goes to the background; the runner then stops ticking and drawing (Metal may not draw in the background) and lifts every finger. On return it resumes where it left off; the tick clock's catch-up cap stops a burst of ticks. Tested with the Home button and relaunch: same process, same game state.
- **Window chrome.** Landscape only, status bar and home indicator hidden, screen edges deferred to the game so a swipe near an edge needs a second swipe to leave.
- **Audio, partly.** cpal opens a CoreAudio RemoteIO output stream (48 kHz stereo) and the logs show it starting; a touch unlocks the player as a key press does on desktop. Whether the music is audible was not checked headlessly. In the simulator the sound goes to the Mac's own output.
- **Packaging (F-142).** `cargo xtask ios <package>` builds the package's binary, writes `dist/ios/simulator/<Name>.app` with an Info.plist (landscape, full screen, iPhone and iPad, empty launch screen, iOS 16 or later, bundle id `dev.linterna.<name>`), signs it ad hoc, and with `--run <udid>` installs and launches it. `--target device` builds an unsigned device bundle (it compiles and links).

## What does not work yet

- **Game controllers.** gilrs has no iOS backend (it falls back to a dummy), so no pads are seen. iOS controllers come from Apple's GameController framework. The plan: a small crate on `objc2-game-controller` that implements the runtime's existing `PadReports` seam, polling `GCController.controllers()` each frame and mapping the extended gamepad to `PadButton` and `PadAxis`; the touch controls hide when a pad is used (`TouchPad::hide` exists). It will likely need `unsafe` for some Objective-C calls, so it belongs in its own crate with `unsafe` allowed and explained, and needs a `cargo deny` check.
- **Hardware keyboards.** winit 0.30 does not deliver physical key events on iOS, so an iPad keyboard does nothing. winit 0.31 or the GameController keyboard (`GCKeyboard`) would cover it.
- **Audio session.** Nothing sets an `AVAudioSession` category, so the default (solo ambient) applies: the silent switch mutes the game and starting it stops the player's own music. Games usually want `ambient`, or `playback` with mixing. Interruptions (a call, Siri) end the cpal stream and nothing reopens it. Both need a few Objective-C calls, which fit in the same small native crate as controllers.
- **Safe areas for the world.** The HUD is safe on phones, but the world view runs under the Dynamic Island and the home indicator. Usually fine for a background, but a game may want to know the insets (winit gives `Window::safe_area`) so its camera keeps the player clear.
- **Games written for keyboards.** Wickwood's title says "Press Space or Enter" and lists keys; a touch build needs different words, for example from a `TouchPad::is_shown` flag passed to the game as a setting. Its backgrounds are 256 pixels tall, so on an iPad the sky ends and the clear colour shows above it.
- **Quick taps.** Keys are sampled once per frame, so a tap shorter than a frame (about 16 ms) can be missed. Real taps are longer, but a short latch would make it certain.
- **iPad windowing.** On iPadOS 26 a landscape-only app opened on an iPad held upright shows in a landscape window inside the portrait screen until the iPad is turned. `UIRequiresFullScreen` is deprecated there; a shipping build should support resizable windows, which the engine already handles because it redraws on every resize.
- **Config files and bug reports.** Desktop games read a live config file from the source folder; on iOS that folder does not exist, so Wickwood skips it there (F-142). F9 bug reports need a keyboard and a writable folder (the app's Documents folder).

## Build and run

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
xcrun simctl launch --console-pty <udid> dev.linterna.wickwood   # launch with the game's stderr attached
```

Any game crate with a binary of the same name works the same way, as long as its `main` does not need files from the source folder.

## Screenshots

In `.scratch/ios/` (not committed): `01-title-iphone.png` (first full-screen frame), `02-touch-controls.png` (title with the stick and buttons), `03-touch-run.png` (running right from the stick), `04-touch-run-jump.png` (after running and jumping, one ember collected), `05-resumed.png` (after Home and relaunch, same state), `06-xtask-release.png` (release build from `cargo xtask ios`), `07-ipad-title.png` (iPad upright, landscape window) and `08-ipad-landscape.png` (iPad turned, full screen).

## Device builds and TestFlight

Nothing was signed or created. A device build or TestFlight upload needs:

- The owner's Apple Developer team ID and an App ID for the bundle id (`dev.linterna.wickwood` today; it should probably move to the owner's own reverse domain).
- A provisioning profile and signing identity, then `codesign` with entitlements (or an Xcode project that does it). A thin Xcode project (for example from XcodeGen) that runs `cargo xtask ios --target device` as a build step and copies the binary is the usual way to get archiving, TestFlight upload and App Store Connect metadata without writing native code.
- An app icon (asset catalog compiled with `actool`), a real launch screen colour, `CFBundleVersion` build numbers, the privacy manifest (`PrivacyInfo.xcprivacy`), and the export compliance key (`ITSAppUsesNonExemptEncryption` false).
- Manual release in App Store Connect, per the owner's standing rule.

## Remaining work by area

| Area | Work | Estimate |
|---|---|---|
| Controllers | Native crate on GameController, `PadReports` adapter, hide touch controls on pad use, test on a real pad | 2 to 3 days |
| Audio | Session category, interruption and route-change handling (reopen the cpal stream), check audible output on a device | 1 to 2 days |
| Keyboard | Hardware keyboard on iPad through winit 0.31 or `GCKeyboard` | 1 day (less if done with controllers) |
| Touch polish | Tap latch, per-game layouts (a second button, hiding the stick), touch-aware prompts in games, translucent controls | 2 days |
| Safe areas | Pass winit's safe area to games or the camera; check every device shape | 1 day |
| Packaging | Icon, launch screen, privacy manifest, versioning, Xcode or XcodeGen wrapper for archive and TestFlight | 2 days, plus the owner's signing setup |
| Device testing | Real iPhone and iPad: frame times, thermal, battery, Metal limits, memory | 2 days |
| Per-game | Wickwood: touch prompts, taller backgrounds for iPad | 1 day per game |

About two to three weeks of focused work for a first shippable iOS build of one game, most of it in controllers, audio and packaging.
