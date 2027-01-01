---
title: "Linterna on iPhone and iPad"
weight: 20
description: "How to make an Xcode project for a Linterna game, run it on an iPhone or iPad, and what the engine does and does not do there."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers running a Linterna game on an iPhone or iPad: setting up a Mac, making the Xcode project, build numbers and App Store screenshots, what the engine does on a phone, and what is not finished. The engine builds for iOS with the same game code as on the desktop. One small crate, `crates/ios_native`, adds the parts that need Apple frameworks: game controllers, the audio session, hardware keyboards, the UIKit window scene and haptics. Most of the iOS-only code is compiled only for iOS, so the engine's tests on a Mac do not run it. The simulator and device behavior below is what the code is written to do; check it on your own device before you ship.

## Set up a Mac once

- Xcode with the iOS platform, and its command line tools selected (`xcode-select -p` shows the path).
- XcodeGen (`brew install xcodegen`). It is only needed to make or change a project.
- The iOS Rust targets for the pinned toolchain (%%RUST_VERSION%%, set in `rust-toolchain.toml`):

```sh
rustup target add --toolchain %%RUST_VERSION%% aarch64-apple-ios-sim aarch64-apple-ios
```

- For a real device: your Apple developer account signed in under Xcode, Settings, Accounts, the phone in that team's development profile, and your team id in the project's untracked `Config/Local.xcconfig` (below).

iOS builds need a macOS host. `cargo xtask ios` stops with an error elsewhere.

## Make the Xcode project for a game

Inside the engine workspace, name the game's package:

```sh
cargo xtask ios coin_rush --xcode
cp ios/CoinRush/Config/Local.xcconfig.example ios/CoinRush/Config/Local.xcconfig
```

Then set `DEVELOPMENT_TEAM` in `Local.xcconfig`. `--out <folder>` puts the project somewhere else (inside the repository) instead of `ios/<Name>/`. A game in its own repository has its own `xtask` that builds the same project with the engine's `devtools` crate (`devtools::ios_xcode`); the commands and flags it takes are defined by that repository's `xtask`, and this page cannot list them. See [A game in its own repository](../build/own-repository.md).

The package needs a binary of the same name, and that binary's `main` must not read files from the source folder (an iOS app has no source folder). The command writes `project.yml` (the XcodeGen spec), `build-rust.sh` (the Run Script) and `Config/Base.xcconfig` plus `Config/Local.xcconfig.example`, then runs `xcodegen`, which makes `<Name>.xcodeproj` and `Info.plist`.

- Names come from the package: `coin_rush` becomes the project, target and app `CoinRush`, shown on the home screen as "Coin Rush", with bundle id `dev.seriousbusiness.CoinRush`.
- Signing is automatic with the team set in `Config/Local.xcconfig`. `Config/Base.xcconfig` leaves `DEVELOPMENT_TEAM` empty and includes `Local.xcconfig` when it exists, so no team id is written into the project. Keep `Local.xcconfig` out of git.
- The project targets iOS 16 and later on iPhone and iPad, in landscape by default, and may be resized. On an iPad it lists all four orientations, because a window there can have any shape. iPadOS then does not ask the game which way up it is played, so `Game::ORIENTATION` does nothing on an iPad and the game turns with it. A game with `Game::MOTION` asks iPadOS 26 and later to hold the screen once it is the way up the game is played; iPadOS may refuse, and before iPadOS 26 the game turns in play. A package with `orientation = "portrait"` under `[package.metadata.linterna]` in its `Cargo.toml` is upright instead, and its `Game::ORIENTATION` must be `Orientation::Portrait` to match (the plist says what iOS may turn the screen to, and the runner locks the window to the game's setting).
- A package with `frame-rate = "fastest"` under `[package.metadata.linterna]` may draw more than 60 frames a second on an iPhone with a 120 Hz screen: it puts `CADisableMinimumFrameDurationOnPhone` in the Info.plist. The game must also ask, with `FrameRate::Fastest` (see [Detail and frame rate on a phone](../3d/drawing.md#detail-and-frame-rate-on-a-phone)). An iPad needs no key. A project made earlier must be generated again.
- It declares the UIKit window scene that apps built with the iOS 27 SDK need, says it uses no non-exempt encryption, and takes the game's version and build number (below).
- When the project folder holds an `Assets.xcassets` (made in Xcode, with an `AppIcon` set), the generator adds it to the target and sets `ASSETCATALOG_COMPILER_APPICON_NAME` to `AppIcon`. Without one the app has no icon.
- There are no Swift or Objective-C sources, unless the game asks for `services`, which adds the `LinternaServices` framework. The Run Script (which declares the built executable as its output) builds the game with cargo for a phone or a simulator, debug or release to match the scheme, in a clean environment (Xcode's iOS settings break the Mac build scripts that cargo also runs), and copies the binary in as the app's executable. The user script sandbox is off for the target because the binary comes from the shared `target/` folder at the repository root.

The default folder `ios/<Name>/` is meant to be committed, so a game's project opens from a known place and its settings are shared. The generator is the only writer of the project files: change `crates/devtools/src/ios_xcode.rs` and regenerate rather than editing them in Xcode. `xtask/tests/ios_fixture_project.rs` and `xtask/tests/ios_fixture_plist.rs` check the output for a fixture package.

## Versions and build numbers

A game's App Store version, `MARKETING_VERSION` in its project, is the package's version as cargo reports it: its own `version`, or the workspace's for `version.workspace = true`. A game that ships sets its own, such as `version = "1.0.0"`, and raises it for each release. The build number, `CURRENT_PROJECT_VERSION`, is `ios_build` under `[package.metadata.linterna]`, and is 1 when unset. App Store Connect needs a higher one for every upload of the same version.

```sh
cargo xtask ios coin_rush --bump-build
```

`--bump-build` adds one to `ios_build` (adding the line, or the table, when missing), reads the manifest back with `cargo metadata`, puts the file back if the number did not take, and regenerates the Xcode project. Commit the manifest and the project together. `--out` works with it too.

## App Store screenshots

```sh
cargo xtask screenshots coin_rush --app-store
cargo xtask screenshots coin_rush --app-store --out .scratch/shots
```

This runs the game's own binary with `LINTERNA_APP_STORE_SCREENSHOTS` set to the folder (default `dist/app-store/<Name>/`) and `LINTERNA_NO_DEVICES=1`. `linterna::Play::run` then opens no window: it draws each of the game's scenes headlessly at each display size App Store Connect asks for, turned for the game's `Game::ORIENTATION`, as opaque PNGs (App Store Connect refuses an alpha channel) named `<folder>/<NN>-<scene>.png`, numbered from 01 in the game's order. No simulator or Xcode is involved. The game's `main` must start with `linterna::Play::run` for this to work. The sizes are the largest of each display in `STORE_DISPLAYS` in `crates/runtime/src/app_store.rs`:

| Folder | Display | Upright size |
|---|---|---|
| `iphone-large` | iPhone Dynamic Island (large), 6.9-inch | 1320 x 2868 |
| `iphone-medium` | iPhone Dynamic Island (medium), 6.3-inch | 1206 x 2622 |
| `iphone-duo-outer` | iPhone Duo, outer screen | 1398 x 2034 |
| `iphone-duo-inner` | iPhone Duo, inner screen | 2007 x 2853 |
| `ipad-13` | 13-inch iPad | 2064 x 2752 |

A landscape game gets the same sizes with width and height swapped. The source comment says the two Duo sizes are required from April 2027 for apps built with the iOS 27.1 SDK or later, and that Apple's page was read on 2026-12-09; check Apple's current rules before you submit.

A game picks its scenes with `Game::store_scenes`, in upload order. The default is one scene, `title`, the first state. A scene is a file name and the inputs stepped from tick 0, one per tick. `hold` repeats an input for some ticks and `wait` steps with no input:

```rust
use linterna::prelude::*;

fn store_scenes() -> Vec<StoreScene> {
    let mut play = Inputs::default();
    play.players[0].buttons = buttons::ACTION;
    vec![StoreScene::new("title"), StoreScene::new("level-1").hold(play, 1).wait(120)]
}
```

Each scene is drawn through `Game::draw_with` with `Platform::touch_screen()` (touch, mobile, touch as the last input, no safe area) and the safe view of the screen at that size, so a game that shows "Tap" prompts on a phone shows them in its store art. The saved achievements and high scores record is empty in these shots.

## What the engine does on iOS

- **Rendering.** The game draws through wgpu on Metal at the screen's native resolution. The simulator's graphics adapter is just below wgpu's default limits, so the engine asks for limits the adapter can meet. The runner does not ask for a fixed window size on iOS.
- **Screen space.** The world view widens or heightens with the screen, as on desktop. Screen-space items (HUD, touch controls) stay on the game's virtual screen (1280 by 720 by default), letterboxed to its shape, so on an iPhone in landscape they sit between side bars that also keep them clear of the Dynamic Island.
- **Touch controls.** By default (`Game::TOUCH` is `TouchMode::Controls`) `runtime::input::TouchPad` turns fingers into player one's default keys: a floating stick on the left half of the screen (A, D, W, S), Action on the rest of the right half (J), and Start at the top middle (Space). Because they are ordinary key presses, every game, binding, recording and replay works with no change. The controls are drawn as screen-space circles, shown from the start on iOS and hidden once a controller is used. Several fingers work at once. A player can move, resize, fade and swap them by holding Start for two seconds; the layout is kept in `touch.json` in the game's data folder. See [Let players move the controls](../build/touch-modes.md#let-players-move-the-controls).
- **Other touch modes.** `TouchMode::DualControls` (a 4-way stick, Action, Secondary and Pause for arcade games) and `TouchMode::Pinball` (flippers, launch, nudge and pause on a 720 by 1280 portrait screen) press keys the same way but draw nothing, so the game draws its own buttons, and lets the player move them if it sets `TOUCH_ADJUST`. `TouchMode::Pointer` gets no touch controls: its first finger moves the pointer and holds the left mouse button until it lifts, so a game played with the mouse plays the same with a finger, and a tap that lands and lifts inside one frame still presses for a frame. `TouchMode::Fingers` also gives the game up to five fingers. See [Touch modes](../build/touch-modes.md).
- **Window.** The status bar and home indicator are hidden, and screen edges are deferred to the game, so a swipe near an edge needs a second swipe to leave the app.
- **Background and return.** When iOS suspends the app, the runner steps one last tick with `buttons::BACKGROUNDED`, then stops ticking and drawing, and releases every finger and key. The first tick after the app returns carries `buttons::RESUMED`. Both are recorded like any input, so a replay pauses at the same tick, and `Inputs::lifecycle()` reads them. The shell (title, pause, saves) treats `BACKGROUNDED` like Back. The tick clock caps catch-up, so a long absence does not cause a burst of ticks.
- **Audio.** cpal opens a CoreAudio output stream, and a touch unlocks the player as a key press does on desktop. `LINTERNA_NO_DEVICES=1` keeps the game from opening the audio device.
- **Audio session.** At start the app sets the Ambient category and activates it, on a worker thread. Ambient mixes with the player's own music, and the Ring/Silent switch and screen lock silence it. While another app's audio plays, game music is silenced and effects keep playing; the music volume setting is kept and given back. Interruptions (calls, Siri, alarms), route changes and media services resets are queued from `AVAudioSession` notifications and run through `audio::SessionPolicy`: the output stream restarts when an interruption ends, when the output moves, and after a media reset (the session is set up again first). `DesktopBackend::restart` keeps the mixer, so voices and volumes carry over. A game that wants the Playback category (sound even with the silent switch on) would need a setting, and none exists.
- **Game controllers.** gilrs has no iOS backend, so `ios_native::pads` polls Apple's GameController framework once a frame (extended gamepad profile only, so the Siri Remote is left out), and `runtime::input::desktop::SnapshotPads` turns each poll into the same pad reports gilrs gives on desktop. Games need no change. A is South, B East, X West, Y North, Menu is Start, Options is Select, shoulders are bumpers, a trigger counts as pressed past half way, and sticks are up positive. `LINTERNA_VIRTUAL_PAD` set in the launch environment (`SIMCTL_CHILD_LINTERNA_VIRTUAL_PAD=1` through simctl) shows Apple's on-screen `GCVirtualController` with a stick, A and B, which connects as an ordinary extended gamepad.
- **Hardware keyboards.** winit's iOS view gives typed text but no key presses or releases, so `ios_native::keyboard` polls `GCKeyboard` for the 85 USB HID usages that have engine keys, and `runtime::input::HidKeys` turns each poll into key presses and releases. Held keys are released when the app goes to the background.
- **VoiceOver.** The window connects to VoiceOver through AccessKit and exposes the game's `Game::ui` widgets, board elements and announcements. The engine's checks have not run it with a real VoiceOver; see [Screen readers](../build/screen-readers.md).
- **Safe area.** The runner reads UIKit's real safe area insets. On a landscape iPhone with a notch or Dynamic Island, where UIKit can still report the portrait insets, it moves the cutout to the left and right edges so the game fills the display without a phantom top margin.
- **Haptics.** A game's rumble for player one that no pad takes becomes one tap of the phone's haptics at that strength, through `UIImpactFeedbackGenerator`, and `ctx.haptic` plays the UIKit feedback of the same name. The engine cannot rumble a pad that is connected to an iPhone, so the phone plays there too. An iPad has no haptics.
- **Motion.** For a game with `Game::MOTION` the runner reads Core Motion once a frame into `Inputs::motion`, and stops in the background. It needs `motion = "why the game uses it"` under `[package.metadata.linterna]`, which becomes `NSMotionUsageDescription`; generate the Xcode project again after adding it. Without the text the engine leaves the sensors alone and says so in the log. See [Tilt, shake and haptics](../build/motion-and-haptics.md).
- **Eyes and face.** For a game with `Game::FACE` the runner reads Apple's face tracking once a frame into `Inputs::face`, and the camera stops in the background. It needs `camera = "why the game uses it"` under `[package.metadata.linterna]`; generate the Xcode project again after adding it. See [Eyes and face](../build/face-and-eyes.md).
- **Saves.** `linterna::data_dir("<Name>")` is Application Support inside the app's sandbox, kept and backed up, not shown in Files.
- **Packaging without Xcode.** `cargo xtask ios <package>` builds the package's binary and writes `dist/ios/simulator/<Name>.app` with an `Info.plist`, signs it ad hoc, and with `--run <udid>` installs and launches it on a booted simulator. `--target device` writes an unsigned `dist/ios/device/<Name>.app` and tells you to open the Xcode project to sign and run it. `--release` builds in release mode. `--run` works only with the simulator target.

## What a game can know and do on a phone

All of this is in the facade (`linterna::prelude` and `linterna::data_dir`) and works on every platform, with desktop defaults where there is nothing to report.

- **`Platform`** reaches `Game::draw_on(state, platform, out)`, which by default calls `draw`. It is never game state and never reaches a tick or a hash, so it changes only what is drawn. `touch` and `mobile` are true on iOS. `last_input` is the `InputKind` the player used last (`Touch`, `KeyboardMouse` or `Controller`; it starts as `Touch` on iOS), and `prefers_touch_prompts()` says whether prompts should say "Tap". `safe_area` is how far in from each edge of the virtual screen the HUD should stay, clear of rounded corners, the camera housing and the home indicator; zero on desktop.
- **The safe view.** `Game::draw_in(state, platform, view, out)`, which by default calls `draw_on`, also receives a `SafeView`: how far from the view's centre, in world units, the screen reaches on each side clear of the covered edges. It is for a HUD placed in world units, as in a portrait game, where `safe_area` (measured on the letterboxed virtual screen) says nothing. See [Portrait and phones](../build/portrait-and-phones.md).
- **The world view** is fitted inside the safe part of the screen while the world still fills it, so the player is never under the Dynamic Island or the home bar. Mouse and touch positions map through the same camera.
- **Rumble.** `ctx.rumble(player, Rumble::new(strength_percent, duration_ms))` in a tick. It travels as an event (kind `game::haptics::RUMBLE`), so it is output, not state, and replays and headless runs ignore it. The windowed runner sends it to the player's pad, or to the phone's haptics (above). `ctx.haptic(Haptic::Success)` asks for a named tap in the same way.
- **Any screen shape.** `Parallax::covering` places enough copies of a background layer to cover the view on any screen from square to very wide, not only the 16:9 the game's camera knows of, and `game::parallax::cover_half_extents` says how much world that is.

## Run on an iPhone or iPad from Xcode

1. Make the project if it is not there yet, and set your team in `ios/<Name>/Config/Local.xcconfig`.
2. Open `ios/<Name>/<Name>.xcodeproj` in Xcode.
3. Plug in or pair the iPhone, and pick it in the run destination menu at the top of the window.
4. Press Run.

The first launch on a phone may ask you to trust the developer, in Settings, General, VPN and Device Management. Rust compiler output shows in Xcode's build log, and the game's own messages in the debug console. The same build works from the command line:

```sh
xcodebuild -project ios/CoinRush/CoinRush.xcodeproj -scheme CoinRush -destination 'generic/platform=iOS Simulator' build
xcodebuild -project ios/CoinRush/CoinRush.xcodeproj -scheme CoinRush -destination 'generic/platform=iOS' -allowProvisioningUpdates build
```

## Build and run in the simulator without Xcode

With the iOS targets installed and one booted simulator (`xcrun simctl boot <udid>`; no Simulator window is needed):

```sh
xcrun simctl list devices booted
cargo xtask ios coin_rush --release --run <udid>
xcrun simctl io <udid> screenshot shot.png
SIMCTL_CHILD_LINTERNA_NO_DEVICES=1 xcrun simctl launch --console-pty <udid> dev.seriousbusiness.CoinRush
xcrun simctl shutdown <udid>
```

`LINTERNA_NO_DEVICES=1` (passed through simctl with the `SIMCTL_CHILD_` prefix) keeps the game from opening the audio device, so checks make no sound. Keep it out of the shared Xcode scheme. Any game crate with a binary of the same name works the same way, as long as its `main` does not need files from the source folder.

## What does not work yet

- **Real-device checks.** Several behaviors depend on hardware or system events that the simulator cannot produce from the command line: buttons and sticks from a real MFi, Xbox or PlayStation controller, connecting and unplugging one mid-game, an iPad hardware keyboard, a phone call or Siri interrupting the audio, headphones unplugged, and the silent switch. The mapping code for controllers, keyboards and the audio session policy is unit-tested, but run these on a device before you rely on them.
- **The App Store and Game Center.** With `services = ["store", "social"]` in its manifest a game sells and has leaderboards; a game that asks for neither gets neither. Purchases were tried only against Xcode's test store, and nobody has signed in to Game Center from a game yet. See [Leaderboards and friends](../build/leaderboards-and-friends.md) and [Set up the stores](store-setup.md).
- **Haptics, motion and several fingers.** The haptics cannot be felt in the simulator, which has no motion sensors either. The motion sensors, the nine named haptics and five fingers in `TouchMode::Fingers` were tried on one iPhone 17 Pro and worked. No other iPhone and no iPad has been tried. The `samples` package makes an app to check them with (see [Tilt, shake and haptics](../build/motion-and-haptics.md#check-a-real-phone)).
- **cpal and the main thread.** The audio session is set up on a worker thread, but cpal 0.18 still calls `setActive` on the main thread itself when it resumes after an interruption. Seeing it needs a real interruption.
- **iPhone Duo.** A game follows the phone while it is opened, bent and closed, and can read where it folds (see [Windows that change size](../build/portrait-and-phones.md#windows-that-change-size-and-folding-phones)). This was tried on Apple's iOS 27.1 simulator, closed, half open and open, and has not run on a phone. To take a picture of that simulator, pass `--display` to `simctl io screenshot`: the display that is off gives a black picture with no error. How the motion axes behave when the phone is open is not known. The fold needs an app built with the iOS 27.1 SDK or later.
- **The browser.** `data_dir` is `None` there. See [Run in the browser](web.md).
- **Quick taps.** Touch controls, polled pads and keyboards are sampled once per frame, so a tap shorter than a frame (about 16 ms) can be missed. Real taps are longer, but a short latch would make it certain.
- **Wide screens.** A wide phone shows more world at the sides than the 16:9 screen a game is laid out for, so near the edge of a level a game may show past its ground. Cover it with backgrounds that fill any screen (`Parallax::covering`).
- **iPad windowing.** A new project may be resized and share the screen, which has not been tried on an iPad. A project generated by an earlier version still has `UIRequiresFullScreen` in its `project.yml`: generate it again with `cargo xtask ios <package> --xcode`.
- **Config files and bug reports.** Desktop games can read a live config file from the source folder; on iOS that folder does not exist, so a game must not need it. F9 bug reports need a keyboard and a writable folder.
- **Device builds and TestFlight.** The generated project has no app icon unless you add an `Assets.xcassets`, and no upload setup. It does write a privacy manifest (`PrivacyInfo.xcprivacy`) covering the required-reason APIs the engine uses. A game that ships still needs an app icon, an App Store Connect record and an archive signed for distribution. See [Release on every platform](releasing.md).

## The native crate and the gate

`crates/ios_native` is one of three crates that allow `unsafe` code (the others are `android_native`, see [Linterna on Android](android.md), and `apple_services`), because every Objective-C message sent through the `objc2` framework crates is an `unsafe fn`. Its root is `#![cfg(target_os = "ios")]`, so it compiles to nothing on every other target, and `#![deny(unsafe_op_in_unsafe_fn)]`. Every `unsafe` block carries a `SAFETY` comment, and everything in it runs on the main thread except the audio session setup, which runs on a worker. Its modules are `audio_session`, `clock` (the time zone), `display_link`, `face`, `haptics`, `keyboard`, `motion`, `pads`, `power` and `scene`. Its dependencies, all for iOS only, are `objc2` 0.6, `block2` 0.6, `objc2-foundation` 0.3, `objc2-game-controller` 0.3 and `objc2-avf-audio` 0.3. `GCVirtualController` is not in the bindings, so it is looked up by class name.

The merge gate's static check (`xtask/src/gate/checks/static_checks.rs`) allows each native crate, matched by both name and folder. For `ios_native`: its `lib.rs` may leave out `#![forbid(unsafe_code)]` only if it has `#![deny(unsafe_op_in_unsafe_fn)]`, it may leave out the workspace lints, and only it may use `objc2-game-controller` and `objc2-avf-audio`. The other three it shares with `apple_services`. Every other crate is checked as before (`xtask/tests/gate_native_crate.rs`). The gate's host runs never compile the crate's contents, so iOS checks such as `cargo clippy --target aarch64-apple-ios-sim -p ios_native -p runtime` have to be run locally.
