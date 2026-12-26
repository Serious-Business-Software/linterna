---
title: "Linterna on Android"
weight: 30
description: "Preview: build a Linterna game as an Android APK or Google Play bundle with cargo xtask android, run it on a device or emulator, and what is untested."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers running a Linterna game on an Android phone or tablet: the tools you need, the `cargo xtask android` commands, versions and signing, Play Store screenshots, and what is not checked. Android is new in %%ENGINE_VERSION%% and it is a preview: it is the least tested platform. The engine's own record shows one check, a debug build of the starter game on an emulator (API 35, software Vulkan) that installed, drew the game with its touch controls, and kept playing after the app was sent to the Home screen and opened again. Nothing in the repository shows a check on a real phone or tablet, with a gamepad, with headphones, with TalkBack or from the Play Store. Run your own checks on real devices before you rely on it.

The game code is the same as on every other platform. A small crate, `crates/android_native`, adds the parts that need the Android NDK and the Java side: the `GameActivity` entry point, logcat output and a panic hook, display cutout insets, audio focus and route events, gamepads, haptics, the time zone and the app's private data folder. Like `ios_native` it is allowed `unsafe` code (JNI calls), and it compiles to nothing on every other target.

## What you need

- The Android SDK (`ANDROID_HOME` or `ANDROID_SDK_ROOT`, else `~/Library/Android/sdk` or `~/Android/Sdk`) with platform 36 and build tools 36.
- The Android NDK, 27 or newer recommended, under `$ANDROID_HOME/ndk/` (or `ANDROID_NDK_HOME`).
- A JDK, 17 or newer (`JAVA_HOME`, or a Homebrew OpenJDK).
- Gradle 9.4.1. The build uses a `gradlew` in the project, else `gradle` on your `PATH`, else a cached Gradle wrapper download in `~/.gradle`.
- `adb`, from the SDK's `platform-tools`, for `--run`.
- The Rust Android targets for the pinned toolchain (%%RUST_VERSION%%, set in `rust-toolchain.toml`). Run it inside the repository so it picks that toolchain:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
```

`armeabi-v7a` also needs `armv7-linux-androideabi`. The generated project targets `minSdk` 26 and `targetSdk` 36.

## What the game crate needs

The package must export `pub fn play() -> anyhow::Result<()>` from `src/lib.rs`, the same function the iOS and desktop mains call. `cargo xtask new <name>` and the engine's starter already have it. On Android, leave out the desktop-only parts, such as a config file read from the source folder, because an installed app has no source folder:

```rust,fragment
pub fn play() -> anyhow::Result<()> {
    let builder = linterna::play::<MyGame>(Config::default());
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let builder = builder.config_file(concat!(env!("CARGO_MANIFEST_DIR"), "/my_game.json"));
    builder.saves().run()
}
```

The build wraps your `play` in a generated `cdylib` (`android_main` calls `linterna::android_native::app::start(app, my_game::play)`), so your crate does not need a `[lib]` section for Android.

## Build and run

From the engine workspace, name the game's package:

```sh
cargo xtask android coin_rush --run
cargo xtask android coin_rush --release --aab
cargo xtask android coin_rush --gradle
```

- `--run` builds a debug APK, installs it with `adb install -r` and starts it, on the one connected device or emulator. Give an adb serial, as `--run <serial>`, when several are connected.
- `--release` builds in release mode (minified with R8, and signed when `signing.properties` is present, below). `--aab` builds a Google Play App Bundle (`.aab`) instead of an APK; it cannot be combined with `--run`.
- `--abi arm64-v8a`, `x86_64` or `armeabi-v7a` picks the processor. The default is `arm64-v8a` for a release build, and for `--run` the ABI that the connected device reports.
- `--gradle` writes (or updates) the Gradle project into `android/<Name>/` without building, so you can commit it or open it in Android Studio. `--out <folder>` puts it somewhere else. A later build uses the committed project when `android/<Name>/` exists.

The build writes the APK or bundle into `dist/android/<Name>/` and prints its path. Names come from the package: `coin_rush` becomes `CoinRush` with the application id `dev.seriousbusiness.coin_rush`. The generated project holds a Kotlin `GameActivity`, ProGuard rules, adaptive launcher icons (a plain placeholder), `build-rust.sh` (which builds the Rust library with the NDK for each ABI) and a `rust/` crate. Generated files are rewritten by the generator, so change the generator in `crates/devtools/src/android_gradle.rs` rather than editing them. A game in its own repository calls the same functions from the engine's `devtools` crate through its own `xtask`, whose commands this page cannot list. See [A game in its own repository](../build/own-repository.md).

## Versions, orientation and signing

- `versionName` is the package's `version` in `Cargo.toml`.
- `versionCode` is `android_version_code` under `[package.metadata.linterna]` (1 when unset), and Google Play needs a higher one for each upload. `cargo xtask android coin_rush --bump-build` adds one and regenerates the project.
- The application id defaults to `dev.seriousbusiness.<package>`. Set `android_application_id` under `[package.metadata.linterna]` to change it (at least two dot-separated parts, each starting with a letter).
- `orientation = "landscape"` or `"portrait"` under `[package.metadata.linterna]` sets the orientation, as on iOS. Set `Game::ORIENTATION` to match.
- The game draws 60 frames a second and tells Android so, which may then slow a faster screen down (Android 11 and later). `FrameRate::Fastest` asks for up to 120 and needs nothing in the manifest (see [Detail and frame rate on a phone](../3d/drawing.md#detail-and-frame-rate-on-a-phone)).
- To sign a release, copy `android/<Name>/signing.properties.example` to `signing.properties` and fill in the path, alias and passwords of your upload keystore. The file is ignored by git, and so are `*.keystore` and `*.jks` files. Keep the keystore outside the repository. Without `signing.properties`, a release build is not signed.
- Release libraries are linked with 16 KB page alignment, as Google Play now requires.

## Play Store screenshots

```sh
cargo xtask screenshots coin_rush --play-store
```

This draws the game's scenes headlessly, with no emulator, at the sizes Google Play asks for (phone 1080 by 1920, 7-inch tablet 1200 by 1920, 10-inch tablet 1600 by 2560, turned for a landscape game) into `dist/play-store/<Name>/`. It uses the same `Game::store_scenes` as the iOS screenshots (see [Linterna on iPhone and iPad](ios.md)). `--out <folder>` puts them elsewhere.

## What the engine does on Android

The window, rendering and input are the same runner as on iOS, with these differences in the details:

- **Rendering.** The game draws through wgpu, which uses Vulkan on Android. When the device reports less than the usual limits, the engine falls back to WebGL2-level limits, and the render plan uses its `Reduced` quality (hard shadows only). When the app goes to the background Android destroys the window, so the engine drops its graphics and builds them again on return while the game's state is kept.
- **Touch.** The same [touch modes](../build/touch-modes.md) as on iOS.
- **Back.** The Back button or gesture is sent as Escape. The shell treats it as Back.
- **Safe area.** The display cutout and the title bar of a window in desktop or freeform mode are read each frame, so `Platform::safe_area` and `DrawCtx::screen` move the HUD clear of them, as on iOS.
- **Background and return.** The app steps one last tick with `buttons::BACKGROUNDED`, and the first tick after it comes back carries `buttons::RESUMED`, as on iOS.
- **Audio.** Sound goes through the same audio player as the other platforms. The engine follows audio focus and route events (a headset unplugged pauses sound) through the same session policy as iOS.
- **Gamepads and haptics.** Pads are polled from Android's input and reported as ordinary pads, and a rumble for player one that no pad takes becomes a phone vibration. The engine cannot rumble a pad that is connected to the phone, so the phone vibrates there too. `ctx.haptic` plays one of Android's built-in effects from Android 10 (API 29), and a timed vibration on Android 8 and 9 and where the phone says it has no such effect.
- **Motion.** For a game with `Game::MOTION` the generated activity listens to the gravity, linear acceleration and gyroscope sensors while it is in front, or to the accelerometer where the phone lacks one of the first two. No permission is needed. See [Tilt, shake and haptics](../build/motion-and-haptics.md).
- **Split screen and folding phones.** The app may be resized and is not started again for it, and the game follows as on iOS (see [Windows that change size](../build/portrait-and-phones.md#windows-that-change-size-and-folding-phones)). It is not told where the screen folds. None of this has been tried on Android.
- **Projects from an earlier engine.** Motion and named haptics live in the generated `MainActivity`. A project generated before they existed still builds and runs, but has no motion and gives a plain vibration for every haptic. Generate it again with `cargo xtask android <package> --gradle`. The inset of a window's title bar is there too.
- **Saves.** `linterna::data_dir("<Name>")` is the app's private internal storage.
- **Screen readers.** TalkBack support is built in through AccessKit, and a release build with R8 needs a keep rule. See [Screen readers](../build/screen-readers.md).

## What is not done or not checked

- The Kotlin for motion and named haptics compiles, in debug and in shrunk release builds, but the engine's tests only read the generated text, so a later change to it is not compiled by the gate. Motion, haptics and `TouchMode::Fingers` have not been tried on a device or an emulator.
- With `services = ["store", "social"]` in its manifest a game sells through Google Play and has Google Play Games, which also needs the `play_games` table; the project of a game that asks for neither has no trace of them. Both were built once, in debug and in shrunk release apps, but the Kotlin for Play Games was changed a little afterwards and that version has not been compiled. The engine's tests only read the Kotlin's text, neither has run on a device or an emulator, and nothing was bought or sent. See [Selling things](../build/selling-things.md), [Leaderboards and friends](../build/leaderboards-and-friends.md) and [Set up the stores](store-setup.md).
- No real device was used in the engine's checks. Emulator behaviour of the graphics driver, audio focus, gamepads, haptics, cutouts and TalkBack are untested on hardware.
- There is no Play Console upload, signing-by-Google setup, privacy form or listing automation. The generated project has a placeholder launcher icon that you replace.
- The browser, a Windows build and a Linux build are separate; see [Run in the browser](web.md) for the web.
