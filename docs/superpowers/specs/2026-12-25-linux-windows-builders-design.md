# Linux and Windows Platform Builders Design

## Intent and Why

`cargo xtask release <game>` currently builds four platforms across three builder crates: `web` (`build_web`), `ios` and `mac` (`build_apple`), and `android` (`build_android`). The platform builders contract (`docs/superpowers/specs/2026-12-21-platform-builders-contract.md`) left Linux and Windows as the next builders to prove out desktop packaging outside the initial set.

This design adds two new workspace builder crates — `crates/build_linux` (`linux`) and `crates/build_windows` (`windows`) — registered in `xtask::platform_builders()`. The goal is to let any Linterna developer on macOS, Linux, or Windows cross-compile ready-to-run Linux and Windows builds from their own machine with the simplest setup and the best player experience: no Docker daemon, no manual Linux sysroot hunting, native MSVC `.exe` binaries on Windows without a stray console window, and broad-glibc Linux binaries that run across desktop Linux distributions.

## Goals, Non-Goals, and Anti-Goals

### Goals
- Implement `builders::Builder` in two independent crates: `crates/build_linux` (`platform() == "linux"`) and `crates/build_windows` (`platform() == "windows"`).
- Support building for Linux and Windows from any host OS that runs Linterna (macOS, Linux, Windows), using native `cargo build` when already on the matching host OS/arch and fast cross-compilation otherwise.
- Eliminate manual Linux sysroot management when cross-compiling by synthesizing cached, ABI-versioned ELF link stubs for the only two link-time Linux libraries Linterna uses (`libasound.so.2` and `libudev.so.1`).
- Package portable, self-contained, deterministic archives (`.tar.gz` for Linux, `.zip` for Windows) in pure Rust using the already-approved `miniz_oxide` crate — zero external `tar`/`zip` CLI dependencies, exact Unix `0o755` executable permissions in `.tar.gz` even when built from Windows, `videos/` staged beside the executable (matching `runtime/src/video.rs`), and `version.json` carrying the release's version, build number, and target triple.
- Hide the Windows console window by default in packaged Windows executables (with an opt-out manifest setting for debugging).
- Register both builders in `xtask::platform_builders()` and update `docs/release.md` and `docs/site/platforms/releasing.md`.
- Satisfy `builders::conformance::check`, unit/integration tests with injectable mock tools (so tests pass on any host without cross-compilers installed), and all merge-gate constraints in `docs/PROCESS.md`.

### Non-Goals
- Code signing (Windows Authenticode via `signtool`/`osslsigncode`, Linux GPG) or store submission (Steam, itch.io, Microsoft Store, Flathub). Portable archives report `Signing::NotNeeded`, matching `build_web`.
- Installers or sandboxed store bundles (MSI, NSIS, MSIX, AppImage, Flatpak, Snap, `.deb`, `.rpm`).
- Windows `.ico` or PE `VERSIONINFO` resource embedding (requires `rc.exe`/`llvm-rc` and game-supplied `.ico` files; deferred to a future step).
- Replacing or modifying `build_apple` (iOS and macOS remain on Xcode/macOS).
- Generating checked-in project directories (`linux/<Name>/` or `windows/<Name>/`) in game repositories; Cargo compiles desktop binaries directly from the game crate.

### Anti-Goals
- **Unversioned Linux `libasound.so.2` link stubs**: `libasound.so.2` uses ELF symbol versioning (`ALSA_0.9` vs `ALSA_0.9.0rc4`, where functions such as `snd_pcm_hw_params_set_rate_near` have incompatible signatures between versions). Linking without exact version tags causes runtime crashes on real Linux machines.
- **Requiring Docker or Podman**: too heavy for developer machines and slow under x86_64 emulation on Apple Silicon.
- **Relying on host `tar` or `zip` binaries**: Windows `tar` does not preserve Unix `0o755` permissions on Linux executables, and host archive tools vary in flags and determinism.
- **Leaking host `pkg-config` paths during Linux cross-compilation**: cross-builds must isolate `pkg-config` strictly to the synthesized sysroot via `PKG_CONFIG_LIBDIR_<target>`.
- **Adding unapproved external crates**: workspace gate rules restrict dependencies to `APPROVED` in `xtask/src/gate/checks/static_checks.rs`.

## Constraints

### Platform Builders Contract (`2026-12-21-platform-builders-contract.md`)
- `Builder::platform()` returns `"linux"` and `"windows"`.
- `Builder::needs()` makes no filesystem changes and returns actionable `Need` messages with exact fix instructions.
- `Builder::prepare()` is idempotent (running twice leaves identical files).
- `Builder::build()` writes only into `out`, returns relative `Artifact` paths that exist inside `out`, and embeds the release version/build in the artifact (`version.json`).
- No credentials are asked for, stored, or printed.

### Workspace and Merge Gate (`docs/PROCESS.md`, `xtask/src/gate/checks/static_checks.rs`)
- Rust edition `2024`, MSRV `1.95.0`, `#![forbid(unsafe_code)]` on every crate root.
- Approved dependencies only: `anyhow`, `miniz_oxide`, `serde_json`, plus workspace crates `builders` and `devtools`. No `tar`, `flate2`, or `zip` crates from crates.io.
- Zero `#[cfg(test)]` in `src/`; all tests live in `tests/*.rs` using only allowed test attributes and unique per-test temporary paths.
- New workspace members `build_linux` and `build_windows` require `--allow-new-member` at the gate; each implementation commit stays within the 300 changed non-test source line limit.
- Registering `linux` and `windows` in `xtask::platform_builders()` changes the default list asserted by frozen test `xtask/tests/release_platforms.rs`, which will require `--allow-protected-edits xtask/tests/release_platforms.rs` when gating that step.

### Linterna Desktop Dependency Reality (Verified)
- **Windows (`x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`)**: default `linterna`/`runtime` features have zero `cc` C compilation and zero `pkg-config` libraries — pure Rust plus standard Windows SDK import libraries (`windows-sys` / `windows`). However, optional features such as `linterna/cloud-http` (`ring`) and `netplay_native` (`aws-lc-sys`) do compile C/assembly via `cc`, and even pure-Rust cross-builds under `cargo-xwin` require an MSVC-compatible LLVM linker (`lld-link`) and `clang-cl` / `llvm-lib` when C crates are enabled.
- **Linux (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`)**: X11 (`x11-dl`), Wayland (`wayland-dlopen`), and Vulkan (`wgpu`/`libloading`) load dynamically at runtime, and `accesskit_unix` is pure Rust. Only two crates probe `pkg-config` at build time: `alsa-sys v0.4.0` (`libasound.so.2`) and `libudev-sys v0.1.4` (`libudev.so.1`). Neither compiles C code or runs `bindgen`.
- **Assets**: sprites, fonts, audio, skeletons, and 3D models compile into the binary via `include_bytes!`. Only `videos/` (listed in `assets.json`) lives beside the executable (`<exe_dir>/videos/`, resolved by `crates/runtime/src/video.rs`).

## Approaches

We evaluated three cross-compilation approaches for macOS, Linux, and Windows hosts:

1. **Approach A — `cargo-zigbuild` for Linux + `cargo-xwin` for Windows *(Selected)***
   - Native `cargo build` when already on the matching host OS/arch (with optional `cargo-zigbuild` on Linux when installed for broad glibc portability); `cargo-zigbuild` + synthesized ABI-versioned `libasound.so.2`/`libudev.so.1` link stubs when cross-compiling Linux; `cargo-xwin` (`*-pc-windows-msvc`) when cross-compiling Windows.
   - *Trade-offs*: Requires installing `zig` + `cargo-zigbuild` for Linux cross-builds and `cargo-xwin` for Windows cross-builds. Delivers fast native-speed builds, no Docker, true MSVC parity on Windows, and broad-glibc binaries on Linux from any desktop OS.
2. **Approach B — `cargo-zigbuild` for both Linux and Windows (`*-pc-windows-gnu`)**
   - Single cross toolchain (`zig` + `cargo-zigbuild`) using Zig's bundled MinGW-w64 libs for Windows.
   - *Trade-offs*: One fewer tool to install, but diverges from native Windows MSVC builds and risks MinGW runtime DLL / DX12 / AccessKit ABI quirks.
3. **Approach C — Containerized `cross` (Docker / Podman)**
   - Builds inside Linux/MinGW containers with real Debian `libasound2-dev`/`libudev-dev` packages.
   - *Trade-offs*: Avoids link stubs, but requires Docker/Podman on every developer machine and suffers slow x86_64 emulation on Apple Silicon.

**Decision**: Approach A (owner asked for the simplest user experience with the best results; chosen as our engineering recommendation).

## Detailed Design

### 1. `crates/build_linux`

- **Public API**:
  - `pub struct Linux { tools: Tools }` implementing `Default` and `Linux::with_tools(tools: Tools) -> Linux`.
  - `pub struct Tools` holding host OS/arch (`host_os: &'static str`, `host_arch: &'static str`), executable paths (`cargo`, `zig`, `cargo_zigbuild`, `pkg_config`: `PathBuf`), and an optional target-checker override (defaulting to `builders::tools::rust_target`) so unit tests run deterministically without real cross-compilers.
- **Platform name**: `"linux"`.
- **Metadata settings** under `[package.metadata.linterna]` (all optional):
  - `linux_targets`: array of strings, default `["x86_64-unknown-linux-gnu"]`. Allowed values: `"x86_64-unknown-linux-gnu"`, `"aarch64-unknown-linux-gnu"`. Non-array, empty, duplicate, or unsupported targets produce a clear error in `prepare` and a `Need` in `needs`.
  - `linux_glibc`: optional string `<major>.<minor>`, default `"2.28"` when using `cargo-zigbuild`. Validated as two ASCII unsigned integers separated by `.` (minimum `2.17`). Applied as `--target <triple>.<glibc>` in Zig mode.
- **Build mode selection per target**:
  - **Zig mode** is used whenever:
    - `host_os != "linux"`, OR
    - `host_arch` does not match the target's arch (`x86_64` vs `aarch64`), OR
    - `linux_glibc` was **explicitly set** in `[package.metadata.linterna]` *(builder call: an explicit glibc floor is a portability contract and must not be silently dropped on a newer Linux host)*, OR
    - `host_os == "linux"` and both `zig` and `cargo-zigbuild` are present (gives broad glibc-2.28 portability automatically).
  - **Native Linux mode** is used when `host_os == "linux"`, `host_arch` matches the target arch, `linux_glibc` is unset, and `zig`/`cargo-zigbuild` are not both installed.
- **`needs(game, release)`**:
  - Validates `linux_targets` and `linux_glibc` (returns a `Need` pointing to the game's manifest on invalid config).
  - For each target: checks the Rust target via `builders::tools::rust_target(&game.root, target)`.
  - In **Zig mode**: checks `zig` on `PATH` (fix: install Zig from ziglang.org or `brew install zig`), `cargo-zigbuild` on `PATH` (fix: `cargo install cargo-zigbuild --locked`), and `pkg-config` or `pkgconf` on `PATH` (with OS-appropriate install guidance).
  - In **Native Linux mode**: checks `pkg-config`/`pkgconf` on `PATH`, and runs `pkg-config --exists alsa` and `pkg-config --exists libudev` (fix: install `libasound2-dev` and `libudev-dev`, or install `zig` + `cargo-zigbuild`).
  - Never creates or modifies files.
- **`prepare(game, release)`**:
  - Validates `linux_targets` and `linux_glibc`. Writes nothing into the game repository (idempotent by construction).
- **Synthesized ABI-Versioned Link-Stub Sysroot** (Zig mode only, during `build`):
  - Located under `<game.root>/target/linterna-linux-sysroot/<target>/` (inside Cargo's ignored `target/` folder; never touches tracked repo files).
  - Contains `lib/` and `pkgconfig/`.
  - Uses a content hash stamp so stubs are only compiled once per target (or when stub definitions change).
  - Compiles two tiny shared libraries via `zig cc -target <zig-triple> -shared -Wl,--soname=<soname> -Wl,--version-script=<map> -o <out>`:
    - `libasound.so.2` (and a regular file copy `libasound.so` — copied rather than symlinked so Windows hosts need no symlink privileges), exporting the exact versioned `snd_*` symbols required by `alsa-sys v0.4.0` under their real upstream ELF symbol versions (`ALSA_0.9`, `ALSA_0.9.0rc4`, `ALSA_0.9.0rc8`, `ALSA_0.9.0rc12`).
    - `libudev.so.1` (and a regular file copy `libudev.so`), exporting the exact versioned `udev_*` symbols required by `libudev-sys v0.1.4` under their real upstream ELF symbol versions (`LIBUDEV_183`, `LIBUDEV_189`, `LIBUDEV_196`, `LIBUDEV_199`, `LIBUDEV_215`, `LIBUDEV_247`).
  - Writes `pkgconfig/alsa.pc` (Version `1.2.8`, `Libs: -L${libdir} -lasound`) and `pkgconfig/libudev.pc` (Version `252`, `Libs: -L${libdir} -ludev`) using forward-slash canonical paths.
  - Passes to `cargo zigbuild`:
    - `PKG_CONFIG=<resolved pkg-config or pkgconf path>`
    - `PKG_CONFIG_ALLOW_CROSS=1`
    - `PKG_CONFIG_LIBDIR_<target_underscored>=<pkgconfig_dir>`
    - Removes `PKG_CONFIG_PATH`, `PKG_CONFIG_PATH_<target_underscored>`, and `PKG_CONFIG_SYSROOT_DIR` so host `.pc` files never leak into the cross build.
  - Note: `libudev-sys v0.1.4`'s `build.rs` also runs an auxiliary host `rustc -l udev` probe for `udev_hwdb_new` and safely sets `hwdb=false` when that probe fails; `gilrs-core` does not use `hwdb`, so this is harmless on non-Linux hosts.
- **`build(game, release, out)`**:
  - For each configured target:
    - Runs `cargo zigbuild --locked --release -p <package> --bin <package> --target <target>.<glibc> --message-format=json-render-diagnostics` (Zig mode) or `cargo build --locked --release -p <package> --bin <package> --target <target> --message-format=json-render-diagnostics` (Native mode) in `game.root`.
    - Extracts the compiled executable path from Cargo's `compiler-artifact` JSON message (with fallback to `target/<target>/release/<package>`).
    - Builds a deterministic `.tar.gz` archive in pure Rust using `miniz_oxide`:
      - Output filename: `<Name>-<version>-<build>-linux-<arch>.tar.gz` (where `<arch>` is `x86_64` or `aarch64`).
      - Root directory inside archive: `<Name>-<version>-<build>-linux-<arch>/`.
      - Contents (sorted by path):
        - `<root>/<package>` (mode `0o755`)
        - `<root>/version.json` (`{"version":"<version>","build":<build>,"target":"<target>"}\n`, mode `0o644`)
        - `<root>/videos/<clip>` (mode `0o644`, if `devtools::assets::video_files_in(&game.dir)` is non-empty, staged via `devtools::assets::copy_videos_in`)
      - Returns `Artifact::new(filename, "tar.gz", Signing::NotNeeded)`.

### 2. `crates/build_windows`

- **Public API**:
  - `pub struct Windows { tools: Tools }` implementing `Default` and `Windows::with_tools(tools: Tools) -> Windows`.
  - `pub struct Tools` holding `host_os: &'static str`, `cargo: PathBuf`, `cargo_xwin: PathBuf`, `llvm_bin: Option<PathBuf>` (auto-detected from `PATH` or keg-only Homebrew LLVM `/opt/homebrew/opt/llvm/bin` and `/usr/local/opt/llvm/bin` so macOS users need not edit `PATH`), and an optional target-checker override for deterministic tests.
- **Platform name**: `"windows"`.
- **Metadata settings** under `[package.metadata.linterna]` (all optional):
  - `windows_targets`: array of strings, default `["x86_64-pc-windows-msvc"]`. Allowed values: `"x86_64-pc-windows-msvc"`, `"aarch64-pc-windows-msvc"`.
  - `windows_console`: boolean, default `false`. When `false`, injects `-C link-arg=/SUBSYSTEM:WINDOWS -C link-arg=/ENTRY:mainCRTStartup` into `CARGO_TARGET_<TARGET_UPPER>_RUSTFLAGS` so double-clicking the game opens only the game window.
  - `windows_crt`: string `"static"` (default) or `"dynamic"` *(builder call: statically linking the MSVC CRT via `-C target-feature=+crt-static` eliminates `VCRUNTIME140.dll` so the `.exe` runs on a clean Windows 10/11 machine without installing the VC++ Redistributable, while `"dynamic"` remains an opt-out for games linking external `/MD` C++ libraries)*. All injected rustflags append to any pre-existing `CARGO_TARGET_<TARGET_UPPER>_RUSTFLAGS` value rather than overwriting it.
- **Build mode selection**:
  - **Native Windows mode** when `host_os == "windows"`: runs `cargo build --locked --release -p <package> --bin <package> --target <target> --message-format=json-render-diagnostics`.
  - **Cross mode** (`host_os != "windows"`): runs `cargo xwin build --locked --release -p <package> --bin <package> --target <target> --message-format=json-render-diagnostics`, prepending `llvm_bin` to `PATH` when LLVM was discovered outside `PATH` (e.g., Homebrew keg-only LLVM).
- **`needs(game, release)`**:
  - Validates `windows_targets`, `windows_console`, and `windows_crt`.
  - Checks each Rust target via `builders::tools::rust_target(&game.root, target)`.
  - In Cross mode *(builder call: checks LLVM cross-linking/C-compile tools upfront per PB Contract rule 4 so `--check` never passes only to fail at link time, and supports games using `linterna/cloud-http` or `netplay_native`)*:
    - Checks `cargo-xwin` on `PATH` (fix: `cargo install cargo-xwin --locked`).
    - Checks `lld-link` and `clang-cl` (either on `PATH` or in standard Homebrew LLVM directories; fix: `brew install llvm` on macOS, or install `lld` + `clang` + `llvm` via the distro package manager on Linux).
  - Never creates or modifies files.
- **`prepare(game, release)`**:
  - Validates `windows_targets`, `windows_console`, and `windows_crt`. Writes nothing into the game repository.
- **`build(game, release, out)`**:
  - For each configured target:
    - Runs the build command in `game.root` with the optional GUI subsystem linker flags.
    - Extracts the compiled `.exe` path from Cargo's JSON output (with fallback to `target/<target>/release/<package>.exe`).
    - Builds a deterministic `.zip` archive in pure Rust using `miniz_oxide`:
      - Output filename: `<Name>-<version>-<build>-windows-<arch>.zip` (where `<arch>` is `x86_64` or `aarch64`).
      - Root directory inside archive: `<Name>-<version>-<build>-windows-<arch>/`.
      - Contents (sorted by forward-slash path):
        - `<root>/<package>.exe`
        - `<root>/version.json` (`{"version":"<version>","build":<build>,"target":"<target>"}\n`)
        - `<root>/videos/<clip>` (if present, via `devtools::assets::copy_videos_in`)
      - Returns `Artifact::new(filename, "zip", Signing::NotNeeded)`.

### 3. Registration and Documentation

- `xtask/Cargo.toml`: add `build_linux = { path = "../crates/build_linux" }` and `build_windows = { path = "../crates/build_windows" }`.
- `xtask/src/lib.rs`: register `.with(build_linux::Linux::default())` and `.with(build_windows::Windows::default())` in `platform_builders()`.
- `xtask/tests/release_platforms.rs`: update the default platform list test to include `"linux"` and `"windows"` (gated with `--allow-protected-edits xtask/tests/release_platforms.rs`).
- `docs/release.md` and `docs/site/platforms/releasing.md`: add `linux` and `windows` to the platform table, document one-time cross-compiler setup (`zig` + `cargo-zigbuild` + `pkg-config` for Linux; `cargo-xwin` + LLVM `lld-link`/`clang-cl` for Windows), and document `linux_targets`, `linux_glibc`, `windows_targets`, `windows_console`, and `windows_crt`.

## Verification Plan

1. **Automated tests (no cross-compilers required)**:
   - `builders::conformance::check` for both `Linux` and `Windows`.
   - `needs` tests covering native vs cross hosts, missing tools (`zig`, `cargo-zigbuild`, `pkg-config`, `cargo-xwin`, `lld-link`/`clang-cl`), explicit vs default `linux_glibc` on Linux hosts, missing Rust targets, and invalid metadata settings.
   - `build` tests using mock `cargo`/`cargo-zigbuild`/`cargo-xwin` scripts verifying:
     - exact command arguments, glibc target suffix, isolated `PKG_CONFIG_*` env vars, Homebrew LLVM `PATH` prepending, and Windows GUI subsystem + `+crt-static` `CARGO_TARGET_*_RUSTFLAGS`;
     - `.tar.gz` validity (magic bytes, CRC32, USTAR checksum, `0o755` executable mode on the binary, `0o644` on data files, `version.json` contents, `videos/` inclusion);
     - `.zip` validity (local headers, central directory, EOCD, CRC32, deflated payload round-trip, `version.json` contents, `videos/` inclusion);
     - deterministic output (two builds produce byte-identical archives).
   - `xtask` registration tests verifying `platform_builders()` includes `linux` and `windows`.
2. **Live cross-compilation verification (on macOS)**:
   - Cross-compile a real Linterna game (`starter` or `pong`) for both `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` once the cross tools/targets are available, and inspect:
     - Linux ELF `DT_NEEDED` (`libasound.so.2`, `libudev.so.1`) and `DT_VERNEED` (`ALSA_0.9`, `ALSA_0.9.0rc4`, `LIBUDEV_183`) + glibc max version `<= 2.28`;
     - Windows PE header (`IMAGE_SUBSYSTEM_WINDOWS_GUI` when `windows_console` is false, `IMAGE_SUBSYSTEM_WINDOWS_CUI` when true) and import table confirming no `VCRUNTIME140.dll` dependency under default static CRT.

## Left to the Builder

- Internal module split within `crates/build_linux/src/` and `crates/build_windows/src/` (keeping each crate self-contained and each commit under the 300-line non-test source limit).
- Authoritative extraction of the ALSA (`ALSA_0.9*`) and udev (`LIBUDEV_*`) versioned symbol tables from `alsa-sys v0.4.0` / `libudev-sys v0.1.4` and upstream Linux ABI maps.
- Exact pure-Rust CRC32, USTAR+gzip, and PKZIP writer implementations (standard RFC 1952 / POSIX.1-1988 / APPNOTE 6.3.x formats using `miniz_oxide`).
- Whether to share helper functions internally or keep each builder crate completely standalone (keeping them standalone is preferred so a downstream game can depend on either crate alone).
