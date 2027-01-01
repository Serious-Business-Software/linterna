# Linterna on iPhone and iPad

How to run a Linterna game on iPhone and iPad, and what the engine does there (steps F-140 to F-162). The engine builds for iOS unchanged, and one small native crate, `crates/ios_native`, adds game controllers, the audio session, hardware keyboards, the UIKit window scene and haptics. The Wickwood game (now in its own repository) runs on the owner's iPhone 17 Pro from Xcode, and on iPhone and iPad simulators. Any game crate gets an Xcode project from one command (`cargo xtask ios --xcode` in a game's repository). Games can ask what device they run on (touch, phone, last input, safe area), rumble, and find a save folder. What is left for a shippable app is device testing, an icon and the App Store paperwork.

## Set up a Mac once

- Xcode (27.1 here) with the iOS platform, and its command line tools selected (`xcode-select -p`).
- XcodeGen: `brew install xcodegen` (2.45 here). Only needed to make or change a project.
- The iOS targets for the pinned toolchain (1.95.0, in `rust-toolchain.toml`):

```sh
rustup target add --toolchain 1.95.0 aarch64-apple-ios-sim aarch64-apple-ios
```

- For a device: your Apple developer account signed in under Xcode, Settings, Accounts, the phone in that team's development profile, and the team id in the project's untracked `Config/Local.xcconfig` (below).

## Make the Xcode project for a game

In a game's own repository (see "A game in its own repository" in the guide), where `cargo xtask` knows its one game:

```sh
cargo xtask ios --xcode                                  # writes ios/<Name>/ and runs xcodegen there
cp ios/<Name>/Config/Local.xcconfig.example ios/<Name>/Config/Local.xcconfig   # then set DEVELOPMENT_TEAM in it
```

Inside the engine, `cargo xtask ios <package> --xcode --out <folder>` does the same for any of its packages. The folder must be inside the repository.

The package needs a binary of the same name whose `main` does not read files from the source folder. The command writes `project.yml` (the XcodeGen spec), `PrivacyInfo.xcprivacy` and `build-rust.sh` (the Run Script), then runs `xcodegen`, which makes `<Name>.xcodeproj` and `Info.plist`. Names come from the package: `coin_rush` becomes the project, target and app `CoinRush`, shown on the home screen as "Coin Rush", with bundle id `dev.seriousbusiness.CoinRush`. Every project signs automatically with the team set in `Config/Local.xcconfig`, which git ignores: `Config/Base.xcconfig` (committed) leaves `DEVELOPMENT_TEAM` empty and includes `Local.xcconfig` when it exists, and `Local.xcconfig.example` shows the one line to set. No team id is ever committed. The project targets iOS 16 and later on iPhone and iPad, may be resized, plays in landscape (or upright, for a package with `orientation = "portrait"` under `[package.metadata.linterna]` in its manifest, M-32), declares the UIKit window scene that iOS 27 requires (F-155), says it uses no non-exempt encryption, and takes the game's version and build number (below). There are no Swift or Objective-C sources: the Run Script builds the game with cargo for a phone or a simulator, debug or release to match the scheme, in a clean environment (Xcode's iOS settings break the Mac build scripts cargo also runs), and copies the binary in as the app's executable. The user script sandbox is off because the binary comes from the shared `target/` folder at the repository root.

The default folder, `ios/<Name>/`, is committed (with `xcuserdata/` ignored), so a game's project opens from a known place and its settings are shared. The generator is the only writer of that folder (and never of `Local.xcconfig`): change `crates/devtools/src/ios_xcode.rs` for the project and build files and `crates/devtools/src/ios.rs` for the privacy manifest, then regenerate rather than editing the files or the project in Xcode. `xtask/tests/ios_fixture_project.rs`, `xtask/tests/ios_fixture_plist.rs` and `xtask/tests/ios_privacy_manifest.rs` check the generator's output for a fixture package, and regenerating a game's project in its own repository leaves its committed files unchanged. Use `--out` for a project that should not be committed.

The generator writes `PrivacyInfo.xcprivacy` into the project and lists it in the target's resources; `cargo xtask ios` writes the same file into the app bundle. It declares no tracking and no collected data, and only the required-reason APIs the engine uses: file timestamps inside the app container (`C617.1`) and system boot time for elapsed time (`35F9.1`). Both copies come from the engine-wide `devtools::ios::PRIVACY_MANIFEST`, and regenerating overwrites any edits to the generated file; a game that uses another required-reason API needs that manifest extended in the engine (an upstream change and release) and the project and app bundle regenerated.

## Versions, build numbers and App Store screenshots

A game's version on the App Store, `MARKETING_VERSION` in its project, is the package's version as cargo reports it: its own `version` in its manifest, or the workspace's for `version.workspace = true`. A game that ships sets its own, such as `version = "1.0.0"`, and raises it for each release by Semantic Versioning. The build number, `CURRENT_PROJECT_VERSION`, is `ios_build` under `[package.metadata.linterna]`, 1 when unset; App Store Connect needs a higher one for every upload of the same version.

```sh
cargo xtask ios --bump-build             # in a game's repository: ios_build 1 -> 2 in crates/<game>/Cargo.toml, then regenerates ios/<Name>/
```

`--bump-build` changes only the `ios_build` line (adding it, or the table, when missing), reads the manifest back with `cargo metadata`, and regenerates the project, so commit the manifest and the project together. `devtools::ios::IosVersion` reads both numbers.

`cargo xtask release` keeps this number and Android's the same (see [release.md](release.md)), so prefer it for a game that ships on both.

```sh
cargo xtask screenshots                     # in a game's repository: dist/app-store/<Name>/
cargo xtask screenshots --out .scratch/shots
```

This builds and runs the game's own binary with `LINTERNA_APP_STORE_SCREENSHOTS` set to the folder, so `linterna::Play::run` opens no window: it draws each of the game's scenes headlessly through `linterna::screenshot`, from the session a window would start, at each display size App Store Connect requires, turned for `Game::ORIENTATION`, as opaque PNGs (App Store Connect refuses an alpha channel) named `<folder>/<NN>-<scene>.png`. No simulator or Xcode is involved. The sizes, the largest of each required display, are `STORE_DISPLAYS` in `crates/runtime/src/app_store.rs`, with Apple's page in a comment:

| Folder | Display | Upright size |
|---|---|---|
| `iphone-large` | iPhone Dynamic Island (large), 6.9-inch | 1320 x 2868 |
| `iphone-medium` | iPhone Dynamic Island (medium), 6.3-inch | 1206 x 2622 |
| `iphone-duo-outer` | iPhone Duo, outer screen (required from April 2027 with the iOS 27.1 SDK) | 1398 x 2034 |
| `iphone-duo-inner` | iPhone Duo, inner screen (the same) | 2007 x 2853 |
| `ipad-13` | 13-inch iPad | 2064 x 2752 |

A game picks its scenes with `Game::store_scenes`, in upload order; the default is one, `title`, the first state. Each scene is a name and the inputs stepped from the start, one per tick:

```rust
fn store_scenes() -> Vec<StoreScene> {
    let mut play = Inputs::default();
    play.players[0].buttons = buttons::ACTION;
    vec![StoreScene::new("title"), StoreScene::new("level-1").hold(play, 1).wait(120)]
}
```

The capture draws with `Game::draw`, as every headless screenshot does, so touch prompts that `draw_on` adds on a phone do not show; a game that wants them in its store art draws them from state in a scene.

## What works

- **Building.** Every crate (winit 0.30, wgpu 30 on Metal, cpal 0.18, gilrs 0.11) compiles for `aarch64-apple-ios-sim` and `aarch64-apple-ios` unchanged. There is no Swift or Objective-C, unless the game asks for `services`, which adds the `LinternaServices` framework; the Objective-C calls go through the `objc2` crates in `crates/ios_native` (see below).
- **Rendering.** wgpu picks the Metal backend (`Apple iOS simulator GPU (Metal)`), `Bgra8UnormSrgb`, Fifo present mode. The game draws at native resolution (2622 by 1206 pixels on an iPhone 17 Pro, scale 3). Two fixes were needed (F-140): the simulator's adapter is just below wgpu's default limits (15 inter-stage shader variables, not 16), so the device now asks for limits the adapter can meet; and the runner no longer asks for a 1280 by 720 window on iOS, which there resizes the view.
- **Screen space and aspect ratios.** The world view widens or heightens with the screen, as on desktop. Screen-space items (HUD, touch controls) are letterboxed to 16:9, so on an iPhone in landscape they sit inside two 239 pixel side bars, which also keeps them clear of the Dynamic Island. On an iPad (about 1.44:1) the bars are above and below.
- **Touch (F-141).** `runtime::input::TouchPad` turns fingers into player one's default keys: a floating stick on the left half (A, D, W, S), Action on the rest of the right half (J) and Start at the top middle (Space). Because they are ordinary key presses, every game, binding, recording and replay works with no change. They are drawn as screen-space circles, shown from the start on iOS and after the first touch elsewhere. Multi-touch works (run and jump at once). Holding Start for two seconds opens a screen where the player moves, resizes, fades and swaps them (TC-9), kept in `touch.json` in the data folder; it has not been tried on a phone. In the simulator a held tap started the Wickwood game, the stick ran right, and running with Action held jumped and collected an ember.
- **Lifecycle.** iOS sends `suspended` when the app goes to the background; the runner steps one last tick with `buttons::BACKGROUNDED` (F-159), then stops ticking and drawing (Metal may not draw in the background) and lifts every finger. On return it resumes where it left off; the tick clock's catch-up cap stops a burst of ticks. Tested with the Home button and relaunch: same process, same game state.
- **Touch as the pointer (M-31).** A game that sets `Game::TOUCH` to `TouchMode::Pointer` gets no touch controls: its first finger down moves the pointer and holds the left mouse button until it lifts, so a game played with the mouse plays the same with a finger. A tap that lands and lifts inside one frame is still pressed for a frame. The Garland game plays this way. `TouchMode::Fingers` (PH-8) works the same and also gives the game up to five fingers in `Inputs::fingers`.
- **Window chrome.** The game's `Game::ORIENTATION` (landscape by default, `Orientation::Portrait` for a portrait game such as Garland, M-31), status bar and home indicator hidden, screen edges deferred to the game so a swipe near an edge needs a second swipe to leave.
- **Audio.** cpal opens a CoreAudio RemoteIO output stream (48 kHz stereo) and the logs show it starting; a touch unlocks the player as a key press does on desktop. Whether the music is audible was not checked headlessly. In the simulator the sound goes to the Mac's own output.
- **Game controllers (F-144, F-145).** gilrs has no iOS backend, so `ios_native::pads` polls Apple's GameController framework (`GCController.controllers`, extended gamepad profile) once a frame, and `runtime::input::desktop::SnapshotPads` turns each poll into the same `PadInput` reports gilrs gives (connect, disconnect, buttons, sticks, triggers) through the existing `DesktopBackend::with_pads` seam. Games need no change. Layout: A South, B East, X West, Y North, Menu Start, Options Select, shoulders as bumpers, a trigger counts as pressed past half way, sticks up positive. The first button press hides the touch controls. `LINTERNA_VIRTUAL_PAD=1` in the launch environment (`SIMCTL_CHILD_LINTERNA_VIRTUAL_PAD=1` through simctl) shows Apple's on-screen `GCVirtualController` with a stick, A and B, which connects as an ordinary extended gamepad.
- **Audio session (F-146, F-147).** The app sets the **Ambient** category at start and activates it. Ambient is the standard choice for a game whose sound is not the point of the app: the Ring/Silent switch and the screen lock silence it, and it mixes with the player's own music instead of stopping it. It does not duck other audio (ducking is for short spoken prompts). While another app's audio plays (`secondaryAudioShouldBeSilencedHint` and its notification), game music is silenced and effects keep playing; the music's volume setting is kept and given back. Interruptions (calls, Siri, alarms), route changes and media services resets are queued from `AVAudioSession` notifications and run through the tested `audio::SessionPolicy`: the output stream restarts when an interruption ends (or on return to the foreground if no end report comes), when the output moves (new device, old device gone, configuration change), and after a media reset the session is set up again first. `DesktopBackend::restart` keeps the mixer, so voices and volumes carry over. cpal 0.18 already resumes its own unit after an interruption that carries the resume hint; the restart covers the other cases. A game that wants `playback` (sound even with the silent switch on) would need a setting; none does today.
- **Hardware keyboards (F-148).** winit's iOS view gives typed text but no key presses or releases, so `ios_native::keyboard` polls `GCKeyboard.coalescedKeyboard` for the 85 USB HID usages that have engine keys, and `runtime::input::HidKeys` turns each poll into key presses and releases. Keys are released when the app goes to the background.
- **Packaging (F-142).** `cargo xtask ios <package>` builds the package's binary, writes `dist/ios/simulator/<Name>.app` with an `Info.plist` (landscape or portrait from package metadata, iPhone and iPad, empty launch screen, iOS 16 or later, bundle id `dev.seriousbusiness.<Name>` since F-150) and `PrivacyInfo.xcprivacy`, signs it ad hoc, and with `--run <udid>` installs and launches it. `--target device` builds an unsigned device bundle (it compiles and links).
- **Videos.** The clips `assets.json` lists are copied into `<Name>.app/videos/`, where the player finds them beside the executable: by `cargo xtask ios <package>`, and in an Xcode build by `build-rust.sh`, which names each clip, so generate the project again after adding, renaming or removing one. Playback has not been checked on a simulator or a device.

## What does not work yet

- **Checks that need a device.** The simulator cannot press a virtual controller's buttons from the command line, attach a real controller, type on a hardware keyboard, produce a call or Siri interruption, flip the silent switch or change the audio route. What was verified there: the virtual controller connects and the framework's connect notifications arrive, the audio session configures without error and other apps' audio is checked at start and on every return, and the game still starts and runs. The mappings behind them are unit-tested. A real device (or simulator input access for the agent) should confirm: buttons and sticks from an MFi, Xbox or PlayStation pad, connect and disconnect mid-game, an iPad keyboard, music under a phone call coming back, headphones unplugged mid-game, the silent switch muting the game, and the player's own music playing alongside with game music silenced.
- **The App Store and Game Center.** With `services = ["store", "social"]` in its manifest a game sells and has leaderboards; a game that asks for neither gets neither. Purchases were tried only against Xcode's test store, and nobody has signed in to Game Center from a game yet. See [Leaderboards and friends](site/build/leaderboards-and-friends.md) and [Set up the stores](site/platforms/store-setup.md).
- **The iPhone Duo on a real phone.** On the iOS 27.1 simulator (2026-12-25) the `samples` and `starter` apps kept running while the phone was closed, opened flat and bent, on its side and upright. The picture filled each screen, `samples::phone` showed the fold flat and bent, the stick worked after opening and after closing, and the buttons kept clear of the camera strip at either end and took a tap there (RD-12). None of it has run on a phone. The black picture recorded earlier was of the display that is off: `simctl io screenshot` returns black for it with no error, so pass `--display` with an id from `simctl io enumerate`. The app of 0.15.0, from before the fold was built, draws correctly there too. The iOS 27.1 simulator runtime runs only the iPhone Duo; iPhone 17 Pro simulators on iOS 27.0 and 26.5, and the owner's iPhone 17 Pro on iOS 27.2.1, drew correctly before RD-1, and no ordinary iPhone has been looked at since.
- **cpal and the main thread.** The audio session is set up on a worker thread (F-156), but cpal 0.18 still calls `setActive` on the main thread itself when it resumes after an interruption. Seeing it needs a real interruption.
- **Haptics and motion on a device.** Neither the tap for a rumble (F-160), the named haptics (PH-10) nor the motion sensors (PH-4) can be tried in the simulator. The named haptics, the motion sensors and five fingers were tried on an iPhone 17 Pro on 2026-12-25 with the `samples` app and worked; the tap for a rumble was not part of that check. `cargo xtask ios samples --xcode --out <folder>` makes the app. The Wickwood game does not rumble yet, because its sounds test requires every event it emits to have a sound.
- **The web.** `data_dir` is `None` there.
- **Level ends on wide screens.** A wide phone shows more world at the sides than the 16:9 screen a game is laid out for, so near the start and end of a level in the Wickwood game it shows past the level's ground. The backgrounds cover it (F-158).
- **Quick taps.** For games using the touch controls, keys are sampled once per frame, so a tap shorter than a frame (about 16 ms) can be missed. Real taps are longer, but a short latch would make it certain.
- **iPad windowing.** On iPadOS 26 a landscape-only app opened on an iPad held upright shows in a landscape window inside the portrait screen until the iPad is turned. Since RD-5 the project does not set `UIRequiresFullScreen` and lists every orientation for an iPad, so its window can have any shape. Apple's documentation says that UIKit does not ask such an app which orientations it supports, so `Game::ORIENTATION` does nothing there: the game turns with the iPad, also when it has the whole screen, and the landscape window described above belongs to projects made before RD-5. For a game with `Game::MOTION`, which a turn would spoil, the runner asks iPadOS 26 and later to hold the screen (`prefersInterfaceOrientationLocked`, RD-13) once it is the way up the game is played. iPadOS may refuse, and does so in a window that is not the whole screen; before iPadOS 26 the game turns. None of this has been tried on an iPad.
- **Quick key taps.** Polled pads and keyboards are sampled once per frame, like the touch controls.
- **Config files and bug reports.** Desktop games read a live config file from the source folder; on iOS that folder does not exist, so the Wickwood game skips it there (F-142). F9 bug reports need a keyboard and a writable folder (`linterna::data_dir` would do).

## Run on an iPhone or iPad from Xcode

1. In the game's repository, make the project if it is not there yet (`cargo xtask ios --xcode`) and set your team in `ios/<Name>/Config/Local.xcconfig`.
2. Open `ios/<Name>/<Name>.xcodeproj` in Xcode.
3. Plug in or pair the iPhone, and pick it in the run destination menu at the top of the window.
4. Press Run.

The first launch on a phone may ask to trust the developer, in Settings, General, VPN and Device Management. Rust compiler output shows in Xcode's build log, and the game's own messages in the debug console. The same works from the command line:

```sh
xcodebuild -project ios/<Name>/<Name>.xcodeproj -scheme <Name> -destination 'generic/platform=iOS Simulator' build
xcodebuild -project ios/<Name>/<Name>.xcodeproj -scheme <Name> -destination 'generic/platform=iOS' -allowProvisioningUpdates build
```

A second game was checked this way (F-162): the Warren game's generated project built for the simulator with `xcodebuild` and showed its first screen on an iPhone 17 Pro simulator.

## What a game can know and do on a phone

All of it is in the facade (`linterna::prelude` and `linterna::data_dir`) and works on every platform, with desktop defaults where there is nothing to report.

- **`Platform`** reaches `Game::draw_on(state, platform, out)`, which by default calls `draw`. It is not game state and never reaches a tick or a hash, so it changes only what is drawn. `touch` and `mobile` are true on iOS. `last_input` is the `InputKind` the player used last (`Touch`, `KeyboardMouse` or `Controller`; it starts as `Touch` on iOS), and `prefers_touch_prompts()` says whether prompts should say "Tap". `safe_area` is how far in from each edge of the 1280 by 720 virtual screen the HUD should keep, clear of rounded corners, the camera housing and the home indicator; zero on desktop. On an iPhone 17 Pro in landscape it is 36 pixels at the bottom (the side insets fall inside the letterbox bars). The Wickwood game uses all of this (F-161): its prompts name the touch controls while the player touches, and its lives and score keep inside the safe area.
- **The safe view** (M-30): `Game::draw_in(state, platform, view, out)`, which by default is `draw_on`, also receives a `SafeView`, how far from the view's centre in world units the screen reaches on each side clear of the covered edges. It is for a HUD placed in world units, as in a portrait game, where `safe_area` (measured in the letterboxed 16:9 screen) says nothing. The Garland game places its HUD from it on a phone and keeps its fixed margins on a desktop (M-33).
- **The world view** is fitted inside the safe part of the screen while the world still fills it (F-157, F-159), so the player is never under the Dynamic Island or the home bar. Mouse and touch positions map through the same camera.
- **Going to the background** shows up as input: the last tick before the app stops carries `buttons::BACKGROUNDED` and the first tick after it returns carries `buttons::RESUMED`, both on player one and read with `Inputs::lifecycle()`. They are recorded like any input, so a replay pauses at the same tick; nothing is added while a replay plays. The shell treats `BACKGROUNDED` like Back, and the Wickwood game pauses on it.
- **Rumble**: `ctx.rumble(player, Rumble::new(strength_percent, duration_ms))` in a tick. It travels as an event (kind `game::haptics::RUMBLE`), so it is output, not state. The windowed runner sends it to the player's pad; on iOS a rumble for player one that no pad takes is one tap of the phone's haptics at that strength. `ctx.haptic(Haptic::Success)` asks for one of nine named taps, which an iPhone plays as the matching UIKit feedback and a pad as a short rumble; if a tick asks for several, the last one plays. An iPad has none.
- **Motion**: `const MOTION: bool = true` fills `Inputs::motion` from Core Motion. It needs `motion = "why the game uses it"` under `[package.metadata.linterna]`, which becomes `NSMotionUsageDescription`, and the project generated again after adding it; without the text the engine leaves the sensors alone. `Inputs::motion` is `None` without a sensor, permission or the text, so a game must be playable without it.
- **Heat, Low Power Mode and 120 Hz**: the engine draws less 3D detail and fewer frames when iOS says the phone is hot (`ProcessInfo.thermalState`) or in Low Power Mode. A game is drawn at 60 frames a second unless it asks for `FrameRate::Fastest` and its package has `frame-rate = "fastest"` under `[package.metadata.linterna]`, which puts `CADisableMinimumFrameDurationOnPhone` in the Info.plist. Rates other than the plain 60 use a `CADisplayLink`; if it stops for three frames, the engine draws by the clock until it comes back, and says so in the log. 60 and 120 both held on an iPhone 17 Pro; lowering detail for heat or Low Power Mode has not been tried on a phone. See `docs/speed-test.md` for measuring and `docs/site/3d/drawing.md` for the levels.
- **Saves**: `linterna::data_dir("<Name>")` is the folder to keep saves in: Application Support on macOS and iOS (inside the app's sandbox on iOS, kept and backed up, not shown in Files), `$XDG_DATA_HOME` or `~/.local/share` on Linux, `%APPDATA%` on Windows, and `None` on the web. The folder may not exist yet.
- **Any screen shape**: `Parallax::covering` places enough copies of a background layer to cover the view on any screen from square to 32:9, not only the 16:9 the game's camera knows of, and `game::parallax::cover_half_extents` says how much world that is (F-158). The Wickwood game's backgrounds use it, so a wide phone or a 4:3 iPad shows no black at the edges while the camera moves.

## Build and run in the simulator without Xcode

With the iOS targets installed (see the setup above) and one booted simulator (`xcrun simctl boot <udid>`; no Simulator window is needed):

```sh
xcrun simctl list devices booted                     # find the UDID
cargo xtask ios --release --run <udid>               # in a game's repository: build, bundle, sign ad hoc, install, launch
xcrun simctl io <udid> screenshot shot.png           # a screenshot, no Simulator window needed
SIMCTL_CHILD_LINTERNA_NO_DEVICES=1 xcrun simctl launch --console-pty <udid> dev.seriousbusiness.<Name>   # sound off, stderr attached
xcrun simctl shutdown <udid>                         # when done
```

`LINTERNA_NO_DEVICES=1` (passed through simctl with the `SIMCTL_CHILD_` prefix) keeps the game from opening the audio device, so checks make no sound; the audio session is still set up and logged. Keep it out of the shared Xcode scheme.

Any game crate with a binary of the same name works the same way, as long as its `main` does not need files from the source folder.

## Screenshots

In `.scratch/ios/` (not committed): `01-title-iphone.png` (first full-screen frame), `02-touch-controls.png` (title with the stick and buttons), `03-touch-run.png` (running right from the stick), `04-touch-run-jump.png` (after running and jumping, one ember collected), `05-resumed.png` (after Home and relaunch, same state), `06-xtask-release.png` (release build from `cargo xtask ios`), `07-ipad-title.png` (iPad upright, landscape window) and `08-ipad-landscape.png` (iPad turned, full screen), `09-virtual-pad.png` (Apple's virtual controller over the game), `10-audio-session-resumed.png` (after a trip to Settings and back with the audio session configured) and `11-keyboard-build.png` (the build with controllers, audio session and keyboard), `12-xcode-build.png` (the simulator app built by the Xcode project), `15-scene-17pro.png` and `17-scene-audio.png` (the scene fix on iOS 26.5 and 27.0), `18-safe-area.png` and `19-resumed.png` (the safe area and a return from Settings), `20-tap-prompts.png` (the Wickwood game's touch prompts) and `21-warren-xcode.png` (the Warren game from its generated project).

## The native crate and the gate

`crates/ios_native` is one of three crates that allow `unsafe` code (the others are `android_native` and `apple_services`), because every Objective-C message sent through the `objc2` framework crates is an `unsafe fn`. Its root is `#![cfg(target_os = "ios")]`, so it compiles to nothing on every other target, and `#![deny(unsafe_op_in_unsafe_fn)]`; every `unsafe` block carries a `SAFETY` comment (clippy's `undocumented_unsafe_blocks` passes). Everything in it runs on the main thread. Its dependencies, all iOS only, are `objc2` 0.6, `block2` 0.6, `objc2-foundation` 0.3, `objc2-game-controller` 0.3 (new to the lock file) and `objc2-avf-audio` 0.3 (already there through cpal); `cargo deny check` passes. `GCVirtualController` is not in the bindings (they come from the macOS headers), so it is looked up by class name.

The merge gate's static check (`xtask/src/gate/checks/static_checks.rs`) allows each of the three, matched by both name and folder: its `lib.rs` may leave out `#![forbid(unsafe_code)]` only if it has `#![deny(unsafe_op_in_unsafe_fn)]`, it may leave out the workspace lints, and only it may use `objc2-game-controller` and `objc2-avf-audio`. `objc2`, `block2` and `objc2-foundation` it shares with `apple_services`. Every other crate is checked as before (`xtask/tests/gate_native_crate.rs`). Host gate runs never compile the crate's contents, so iOS checks (`cargo clippy --target aarch64-apple-ios-sim -p ios_native -p runtime`) stay local until a gate lane can build for iOS.

## Device builds and TestFlight

Development builds on real devices work through the generated Xcode project. A game that ships to TestFlight and the App Store still needs an app icon (an asset catalog), an App Store Connect record, an archive with Apple Distribution signing built from a clean `main`, and manual release in App Store Connect. The privacy manifest is written by the generator from the engine-wide manifest; a game that uses required-reason APIs beyond the engine's needs that manifest extended in the engine (an upstream change and release) and its project regenerated.

## Remaining work by area

| Area | Work | Estimate |
|---|---|---|
| Controllers, audio, keyboard | Done (F-144 to F-148, F-156); test real pads, interruptions, routes, the silent switch and an iPad keyboard on a device | 1 day |
| Gate | Done (F-153); an iOS clippy lane would catch iOS-only breakage | half a day |
| Touch polish | Tap latch, per-game layouts (a second button, hiding the stick), translucent controls | 2 days |
| Device API | Done (F-157 to F-161), on the web too | half a day |
| iPhone Duo | Look at a game closed, bent and open on a phone; keep widgets clear of the fold | 1 day |
| Packaging | Project generator done (F-162), versions, build numbers and store screenshots done (Q3-1 to Q3-3), privacy manifest generated; icon and archive for the first game that ships | 1 day |
| Device testing | Real iPhone and iPad: frame times, thermal, battery, memory, haptics | 2 days |

About a week of focused work for a first shippable iOS game, most of it in device testing, touch polish and packaging.
