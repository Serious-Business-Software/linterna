---
title: "Release on every platform"
weight: 5
description: "One command, cargo xtask release, builds a game for the web, iPhone and iPad, the Mac, Android, Linux and Windows at one version and build number, all or nothing. Covers versions, what each platform needs and writing your own platform builder."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers releasing a game, new in %%ENGINE_VERSION%%. Nothing is uploaded to a store.

One command builds a game for the web, iPhone and iPad, the Mac, Android, Linux and Windows, at one version and one build number:

```sh
cargo xtask release coin_rush --bump minor
```

The files go to `dist/release/CoinRush/<version>-<build>/`, one folder per platform, with a `release.json` that records the version, the build number, the commit and each file. The folder appears only when every platform built, so a release is never half there. Nothing is uploaded, and no commit or tag is made: commit the changed manifest and projects yourself.

| Option | What it does |
|---|---|
| `--check` | Says what this machine lacks for each platform, and how to fix it. Changes nothing |
| `--bump <build, patch, minor, major or 1.2.0>` | Moves the version first. Every bump raises the build number, `build` alone keeps the version |
| `--platform web,android` | Releases fewer platforms |
| `--unsigned` | Builds without signing, to try the whole release. The folder's name ends in `-unsigned`, and the files cannot go to a store |
| `--path <folder>` | The game's own repository, for a game made with `cargo xtask new <name> --path <folder>` |

## The version

The version is the game package's own `version`, three numbers such as `1.2.0`. The build number is `ios_build` and `android_version_code` under `[package.metadata.linterna]`, which a bump always sets to the same number, one more than the higher of the two. A release refuses to start while they differ, which happens after `cargo xtask ios --bump-build` or `cargo xtask android --bump-build` alone. A game that shares its workspace's version gets one of its own on its first bump.

If a build fails after a bump, the manifest is already at the new version: fix the problem and run the command again without `--bump`.

## What each platform needs

| Platform | Makes | Needs, once |
|---|---|---|
| `web` | `site/`, a folder for any web server | The `wasm32-unknown-unknown` target, and the game's default config as `<package>.json` beside its manifest |
| `ios` | An `.ipa` for the App Store | A Mac with Xcode and XcodeGen, `ios/<Name>/Config/Local.xcconfig` with your team id, and an app icon in `ios/<Name>/Assets.xcassets`. See [iOS](ios.md) |
| `mac` | A `.pkg` for the Mac App Store, or a zip | The same, in `mac/<Name>/`, and both Mac targets |
| `android` | An `.aab` for Google Play | The Android SDK and NDK, and `android/<Name>/signing.properties`. See [Android](android.md) |
| `linux` | A portable `.tar.gz` per target (`x86_64` by default), with the binary, `version.json` and `videos/` | The Linux Rust target (`x86_64-unknown-linux-gnu`); on macOS/Windows (or to pin glibc on Linux), `zig`, `cargo-zigbuild` and `pkg-config`/`pkgconf` (on matching-arch Linux without Zig, `libasound2-dev` and `libudev-dev`) |
| `windows` | A portable `.zip` per target (`x86_64` by default), with the `.exe`, `version.json` and `videos/` | The Windows MSVC Rust target (`x86_64-pc-windows-msvc`); on macOS/Linux, `cargo-xwin` and LLVM (`lld-link` and `clang-cl`, e.g. `brew install llvm lld`) |
| `playdate` | A `.pdx` folder for the device and its simulator, of a [one-bit game](one-bit-handhelds.md). Only when `--platform` names it | A Mac, the Playdate SDK, and the `linterna-playdate` project, whose folder is in `LINTERNA_PLAYDATE_PROJECT` |

A release writes each platform's project the first time and brings it up to date after that. Commit those folders, and `Cargo.lock`, which a release makes if the game has none yet. Your team id and `signing.properties` are ignored by git, and signing itself is done by Xcode and Gradle: the command never reads a password.

**Web.** A game with a `<game>_web` crate (see [A game in its own repository](../build/own-repository.md)) is built from that crate and its `web/` folder. Any other game gets `web/<Name>/`: a small generated crate, and `page/`, which is written once and then yours to change. Four keys under `[package.metadata.linterna]` describe the game to it: `web_game`, the type that implements `Game` (default `CoinRush` for `coin_rush`); `web_player`, `"plain"` (the default), `"saves"` or `"shell"`; `web_sounds`, the function that returns the game's sounds, such as `"sounds::sounds"`; and `web_features`, the game's own features to turn on, such as `["audio"]` when its sounds need one, since the browser build turns its default features off. Without `web_sounds` the game is silent in the browser. The site's `version.json` says what is deployed.

**Mac.** `mac_distribution = "direct"` makes a Developer ID app in a zip in place of a Mac App Store package. It is signed but not notarized, so a player's Mac refuses it until you notarize it with `xcrun notarytool`. `mac/<Name>/Config/<Name>.entitlements` is written once and then yours: it starts with the sandbox, the network and game controllers.

**Linux.** No project folder is written into the repository. When cross-compiling (or when `zig` and `cargo-zigbuild` are installed on Linux), `build_linux` synthesizes cached, ABI-versioned link stubs for `libasound.so.2` and `libudev.so.1` inside `target/` so no Docker container or manual sysroot is needed. Two optional keys under `[package.metadata.linterna]` configure it: `linux_targets` (default `["x86_64-unknown-linux-gnu"]`; also accepts `"aarch64-unknown-linux-gnu"`) and `linux_glibc` (default `"2.28"` in Zig mode; explicitly setting it requires Zig so the glibc floor is not silently dropped).

**Windows.** No project folder is written into the repository. On macOS and Linux, `build_windows` cross-compiles MSVC binaries with `cargo-xwin` and automatically finds keg-only Homebrew LLVM (`/opt/homebrew/opt/llvm/bin`, `/usr/local/opt/llvm/bin`). By default it builds a GUI executable with no console window and a statically linked MSVC CRT (no `VCRUNTIME140.dll` redistributable required). Three optional keys under `[package.metadata.linterna]` configure it: `windows_targets` (default `["x86_64-pc-windows-msvc"]`; also accepts `"aarch64-pc-windows-msvc"`), `windows_console` (default `false`; set `true` to keep a console window) and `windows_crt` (`"static"`, the default, or `"dynamic"`).

**Playdate.** Releases a [one-bit game](one-bit-handhelds.md) that runs on `handheld`, with its sound, saves and pausing. Only some games can do that, so a release leaves this platform out unless `--platform playdate` names it. The code that talks to the device cannot be part of the engine: it is in a project of its own, `linterna-playdate`, which is not public. `LINTERNA_PLAYDATE_PROJECT` is its folder and `PLAYDATE_SDK_PATH` the SDK's (default `~/Developer/PlaydateSDK`). The project builds the game with the engine and the locked versions that the game has, and refuses a program the device could not load. Before anything is built, the release says whether the game draws in one bit, runs on `handheld` and does without the standard library, and which crates do not. Optional keys under `[package.metadata.linterna]`: `playdate_runner` (the function a device starts, default `<package>::runner`), `playdate_features` (the game's default features are off), `playdate_name`, `playdate_author`, `playdate_description` and `playdate_bundle_id` (default `dev.seriousbusiness.<package>`; the system keeps a game's saves under it, so do not change it later). No game released this way has run on a device yet.

**Store settings.** What a game needs to sell things or sign players in goes with the platform's project: entitlements and a StoreKit configuration for iOS and the Mac, Google's libraries for Android. [Set up the stores](store-setup.md) lists what to make in each console first.

## Write a builder

Each platform is a builder: a crate of its own that implements `builders::Builder`. The seven above are `build_web`, `build_apple`, `build_android`, `build_linux`, `build_windows` and `build_playdate`, and nothing in the engine or the release treats them specially. A builder for another system depends only on `builders`, so it can live in any repository, a private one included.

```rust,fragment
use anyhow::Result;
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing, tools};
use std::path::Path;

pub struct Handheld;

impl Builder for Handheld {
    fn platform(&self) -> &str {
        "handheld"
    }
    fn needs(&self, _: &GameInfo, _: &Release) -> Vec<Need> {
        let missing = tools::on_path("handheld-pack").is_none();
        let need = Need::new("The handheld kit", "Install it from its maker's site.");
        missing.then_some(need).into_iter().collect()
    }
    fn prepare(&self, game: &GameInfo, release: &Release) -> Result<()> {
        // Write or refresh the system's project in game.root. A second run must change nothing.
        Ok(())
    }
    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        // Build into `out` and say what is there.
        Ok(vec![Artifact::new("game.pack", "pack", Signing::Unsigned)])
    }
}
```

A game's own `xtask` adds it beside the engine's:

```rust,fragment
Builders::new()
    .with(build_web::Web)
    .with(build_apple::Ios::default())
    .with(handheld_builder::Handheld)
    .release(&root, &args)?;
```

`args` is `builders::ReleaseArgs`, a `clap` struct with the options above. In a test, `builders::conformance::check` holds your builder to what a release relies on, and `check_build` builds a game with it on a machine that has the system's tools.

A builder only packages a game that already runs on its system. Rust, the window and the graphics have to work there first; [Platform ports](porting.md) says how far the engine side has come.
