# Linux and Windows Platform Builders Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `crates/build_linux` (`linux`) and `crates/build_windows` (`windows`) implementing `builders::Builder`, supporting cross-compilation from macOS, Linux, and Windows via `cargo-zigbuild` (with ABI-versioned `libasound`/`libudev` link stubs) and `cargo-xwin`, and register both in `xtask::platform_builders()`.

**Architecture:** Two standalone workspace builder crates (`build_linux` and `build_windows`) implement `builders::Builder` with injectable `Tools` structs for deterministic testing, pure-Rust archive writers built on `miniz_oxide` (`.tar.gz` with explicit `0o755` executable bits on Linux, `.zip` on Windows), and `devtools::assets::copy_videos_in` for `videos/` staging beside the binary. `build_linux` synthesizes cached, ABI-versioned ELF link stubs (`libasound.so.2` and `libudev.so.1`) plus isolated `.pc` files under `target/linterna-linux-sysroot/<target>/` using `zig cc -shared -Wl,--version-script=...` so Linux cross-compilation works without Docker or manual sysroots.

**Tech Stack:** Rust 2024 (`rust-version = "1.95.0"`), `builders`, `devtools`, `anyhow`, `serde_json`, `miniz_oxide`, `zig` + `cargo-zigbuild` + `pkg-config`/`pkgconf` (Linux cross), `cargo-xwin` + LLVM `lld-link`/`clang-cl` (Windows cross).

**Spec:** `docs/superpowers/specs/2026-12-25-linux-windows-builders-design.md`

## Global Constraints

- Rust edition `2024`, MSRV `1.95.0`, `[lints] workspace = true`, `#![forbid(unsafe_code)]` at every crate root (`src/lib.rs`).
- Approved external dependencies only (`xtask/src/gate/checks/static_checks.rs`): `anyhow`, `miniz_oxide`, `serde_json`, plus workspace crates `builders` and `devtools`. No `tar`, `flate2`, or `zip` crates from crates.io.
- Zero `#[cfg(test)]` in `src/`; all tests live in `tests/*.rs` using only allowed test attributes (`#[test]`, `#[allow(..)]`, doc comments, `#[derive(..)]`, `#[should_panic(expected = "..")]`) and unique per-test temp directories (combine `std::process::id()` with a static `AtomicU32` counter or test name).
- Each non-test commit must stay under 300 changed lines in non-test Rust source (`docs/PROCESS.md` 6.1). New workspace members require `--allow-new-member` at gate time; editing `xtask/tests/release_platforms.rs` requires `--allow-protected-edits xtask/tests/release_platforms.rs`.
- `Builder::needs` changes no files and returns non-empty `what` and `fix` strings. `Builder::prepare` is idempotent and writes nothing into the game repo. `Builder::build` writes only into `out` and reports relative `Artifact` paths with `Signing::NotNeeded`.
- No credentials are requested, stored, or printed; no symlinks are created in the sysroot (copy `.so.2` -> `.so` so Windows hosts need no symlink privileges).

## Review Focus

- **Pre-existing `CARGO_TARGET_*_RUSTFLAGS` preservation (Windows):** When a caller already has `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS` set (e.g. `-C lto`), `build_windows` must append its GUI subsystem and `+crt-static` flags rather than overwriting the existing flags. (Pinned in Task 2.)
- **Host `PKG_CONFIG_PATH` / `PKG_CONFIG_SYSROOT_DIR` leakage (Linux):** When the host environment sets `PKG_CONFIG_PATH` or `PKG_CONFIG_SYSROOT_DIR` (common on macOS Homebrew or cross containers), `build_linux` must unset them and set `PKG_CONFIG_LIBDIR_<target_underscored>` + `PKG_CONFIG_ALLOW_CROSS=1` so `pkg-config` reads only the synthesized stub `.pc` files. (Pinned in Task 5.)
- **Long archive paths (> 100 bytes) in USTAR `.tar.gz` (Linux):** Deeply nested video paths or long game/version names exceeding USTAR's 100-byte name field must split cleanly across the 155-byte `prefix` + 100-byte `name` fields (or fail with a clear error if unsplittable past 255 bytes) rather than silently truncating. (Pinned in Task 3.)
- **Explicit `linux_glibc` on matching-arch Linux without `zig` (Linux):** If `[package.metadata.linterna]` explicitly sets `linux_glibc = "2.28"`, building on a matching-arch Linux host without `zig` or `cargo-zigbuild` must report them in `needs()` and refuse silent native fallback; omitting `linux_glibc` allows native Linux fallback. (Pinned in Task 5.)
- **Empty files & duplicate/nested video paths in `.zip` and `.tar.gz`:** Both pure-Rust archive writers must handle 0-byte files cleanly (valid CRC32 = `0`, valid deflate/stored payload) and normalize path separators to `/` on Windows hosts without producing invalid archives. (Pinned in Tasks 1 and 3.)

---

## File Structure

- `crates/build_windows/Cargo.toml` — crate manifest (`anyhow`, `builders`, `devtools`, `miniz_oxide`, `serde_json`).
- `crates/build_windows/src/archive.rs` — deterministic pure-Rust PKZIP writer (`ZipWriter`, CRC32, `miniz_oxide` deflate).
- `crates/build_windows/src/tools.rs` — `Tools` struct, `PATH` + Homebrew keg-only LLVM discovery (`lld-link`, `clang-cl`), target check, `CARGO_TARGET_*_RUSTFLAGS` assembly.
- `crates/build_windows/src/lib.rs` — `Windows` builder, metadata parsing (`windows_targets`, `windows_console`, `windows_crt`), `Builder` impl.
- `crates/build_windows/tests/archive.rs` — PKZIP format, CRC32, deflate round-trip, empty-file, determinism tests.
- `crates/build_windows/tests/windows_builder.rs` — conformance, `needs`, metadata validation, rustflags preservation, Homebrew LLVM `PATH` prepending, mock build + `version.json` tests.
- `crates/build_windows/tests/windows_videos.rs` — `videos/` staging beside `<package>.exe` in `.zip`.
- `crates/build_linux/Cargo.toml` — crate manifest (`anyhow`, `builders`, `devtools`, `miniz_oxide`, `serde_json`).
- `crates/build_linux/assets/alsa.sym` — authoritative `libasound.so.2` versioned symbol table (`ALSA_0.9`, `ALSA_0.9.0rc4`, `ALSA_0.9.0rc8`, `ALSA_0.9.0rc12`).
- `crates/build_linux/assets/udev.sym` — authoritative `libudev.so.1` versioned symbol table (`LIBUDEV_183`, `LIBUDEV_189`, `LIBUDEV_196`, `LIBUDEV_199`, `LIBUDEV_215`, `LIBUDEV_247`).
- `crates/build_linux/src/archive.rs` — deterministic pure-Rust USTAR + RFC 1952 gzip writer (`TarGzWriter`, CRC32, `miniz_oxide` deflate, `0o755`/`0o644` modes, USTAR prefix split).
- `crates/build_linux/src/sysroot.rs` — parses `alsa.sym`/`udev.sym`, generates `.c` stubs + GNU `--version-script` `.map` files + `.pc` files, compiles cached `libasound.so.2` (`libasound.so`) & `libudev.so.1` (`libudev.so`) via `zig cc`.
- `crates/build_linux/src/tools.rs` — `Tools` struct, host OS/arch detection, `zig`/`cargo-zigbuild`/`pkg-config`/`pkgconf` discovery, `PKG_CONFIG_*` isolation env construction.
- `crates/build_linux/src/lib.rs` — `Linux` builder, metadata parsing (`linux_targets`, `linux_glibc`), Native vs Zig mode selection, `Builder` impl.
- `crates/build_linux/tests/archive.rs` — USTAR header checksum, `0o755` mode, >100-byte prefix split, empty-file, gzip CRC32/ISIZE round-trip, determinism tests.
- `crates/build_linux/tests/sysroot.rs` — `.c` stub and `.map` version script generation (`ALSA_0.9`, `ALSA_0.9.0rc4`, `LIBUDEV_183`), `.pc` forward-slash paths, cache stamp skip, copy (no symlink) verification.
- `crates/build_linux/tests/linux_builder.rs` — conformance, native vs zig mode, explicit vs default `linux_glibc`, `needs`, isolated `PKG_CONFIG_*` env, mock build + `version.json` tests.
- `crates/build_linux/tests/linux_videos.rs` — `videos/` staging beside `<package>` in `.tar.gz`.
- `xtask/Cargo.toml`, `xtask/src/lib.rs`, `xtask/tests/release_platforms.rs`, `xtask/tests/release_desktop_platforms.rs`, `docs/release.md`, `docs/site/platforms/releasing.md` — registration and docs.

---

### Task 1: `build_windows` Crate Scaffold and Deterministic Pure-Rust `.zip` Writer

**Files:**
- Create: `crates/build_windows/Cargo.toml`
- Create: `crates/build_windows/src/archive.rs`
- Create: `crates/build_windows/src/lib.rs` (initial module export)
- Test: `crates/build_windows/tests/archive.rs`

**Interfaces:**
- Produces:
  - `pub struct build_windows::archive::ZipEntry { pub path: String, pub bytes: Vec<u8> }`
  - `pub fn build_windows::archive::write_zip(dest: &std::path::Path, entries: &[ZipEntry]) -> anyhow::Result<()>`
  - `pub fn build_windows::archive::crc32(bytes: &[u8]) -> u32`

- [ ] **Step 1: Create `crates/build_windows/Cargo.toml` and write failing test `crates/build_windows/tests/archive.rs`**

`Cargo.toml` uses workspace metadata (`version`, `edition`, `rust-version`, `license`, `repository`, `readme`, `keywords`, `categories`, `publish = false`, `[lints] workspace = true`) and depends on `anyhow = "1"`, `builders = { path = "../builders" }`, `devtools = { path = "../devtools" }`, `miniz_oxide = "0.8"`, `serde_json = "1"`.

`tests/archive.rs` verifies:
- `zip_round_trips_deflated_and_empty_entries_deterministically`: writes `entries` in unsorted order including a non-empty binary payload, a nested `videos/intro.ogv` entry (testing backslash normalization if passed or forward slashes), and a 0-byte empty file; reads back the `.zip`, parses PKZIP local file headers (`0x04034b50`), central directory headers (`0x02014b50`), and EOCD (`0x06054b50`), verifies entries are sorted by path, verifies CRC32, inflates payloads via `miniz_oxide::inflate::decompress_to_vec` and asserts byte-for-byte equality; writes a second time and asserts the two `.zip` files are byte-identical.
- `zip_rejects_invalid_entry_paths`: asserts empty path, leading `/`, or `..` path component returns `Err`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p build_windows --test archive`
Expected: FAIL to compile (`archive` module / `write_zip` missing).

- [ ] **Step 3: Implement `crates/build_windows/src/archive.rs` and expose `pub mod archive;` in `crates/build_windows/src/lib.rs`**

`src/lib.rs` starts with `#![forbid(unsafe_code)]`.
`src/archive.rs`:
- IEEE 802.3 CRC32 (`0xEDB8_8320` polynomial, pure Rust table).
- `write_zip`: validates every entry path (non-empty, normalized `/` separators, no leading `/`, no `..`, no duplicate paths), sorts entries by normalized path, compresses each entry with `miniz_oxide::deflate::compress_to_vec(bytes, 6)` (method `8` deflate for non-empty, or method `0` stored when empty or compressed isn't smaller), writes standard PKZIP local file headers (version needed `20`, fixed DOS time `0` / date `0x0021` = 1980-01-01, CRC32, compressed/uncompressed sizes), then central directory records, then EOCD. Rejects total archive or entry > `u32::MAX` cleanly with an error.

- [ ] **Step 4: Run tests and clippy**

Run: `cargo test -p build_windows && cargo clippy -p build_windows --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/build_windows/Cargo.toml crates/build_windows/src/ crates/build_windows/tests/archive.rs
git commit -m "[BW-1] Add build_windows crate and deterministic pure-Rust zip archive writer"
```

---

### Task 2: `build_windows` Builder (`needs`, `prepare`, `build`, Homebrew LLVM Discovery, GUI Subsystem & Static CRT)

**Files:**
- Create: `crates/build_windows/src/tools.rs`
- Modify: `crates/build_windows/src/lib.rs`
- Test: `crates/build_windows/tests/windows_builder.rs`
- Test: `crates/build_windows/tests/windows_videos.rs`

**Interfaces:**
- Consumes: `crate::archive::{ZipEntry, write_zip}`, `builders::{Artifact, Builder, GameInfo, Need, Release, Signing, tools}`, `devtools::assets::copy_videos_in`
- Produces:
  - `pub struct build_windows::Tools { pub host_os: &'static str, pub cargo: PathBuf, pub cargo_xwin: PathBuf, pub llvm_bin: Option<PathBuf>, pub target_installed: Option<fn(&Path, &str) -> bool> }` (`Default`)
  - `pub struct build_windows::Windows` (`Default`, `pub fn with_tools(tools: Tools) -> Windows`, `impl Builder for Windows`)

- [ ] **Step 1: Write failing tests `crates/build_windows/tests/windows_builder.rs` and `crates/build_windows/tests/windows_videos.rs`**

`tests/windows_builder.rs`:
- `the_windows_builder_conforms`: runs `builders::conformance::check(&Windows::with_tools(...), &game)`.
- `cross_host_needs_checks_target_cargo_xwin_and_llvm`: on `host_os = "macos"` with missing tools/target, asserts `needs()` returns `Need` entries naming the Rust target, `cargo-xwin`, and LLVM (`lld-link`/`clang-cl`) with actionable install fixes, and leaves zero files changed.
- `native_windows_host_only_needs_rust_target`: on `host_os = "windows"` with `cargo_xwin` and `llvm_bin` absent, asserts `needs()` reports zero missing cross tools when target is installed.
- `invalid_metadata_is_refused_in_needs_and_prepare`: tests bad `windows_targets` (empty, unknown triple, duplicate), non-bool `windows_console`, and invalid `windows_crt` (`"bogus"`).
- `cross_build_packages_zip_with_version_gui_subsystem_static_crt_and_preserves_rustflags`: uses a mock `cargo` script that records its args, `PATH`, and `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS`, emits a Cargo `compiler-artifact` JSON line pointing to a fake `.exe`, and verifies:
  - `cargo xwin build --locked --release -p coin_rush --bin coin_rush --target x86_64-pc-windows-msvc --message-format=json-render-diagnostics` was invoked;
  - `llvm_bin` was prepended to `PATH`;
  - `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS` contains `-C target-feature=+crt-static`, `-C link-arg=/SUBSYSTEM:WINDOWS`, `-C link-arg=/ENTRY:mainCRTStartup`, AND preserves any pre-existing value (Review Focus #1);
  - `windows_console = true` omits `/SUBSYSTEM:WINDOWS` while keeping `+crt-static`; `windows_crt = "dynamic"` omits `+crt-static`;
  - Artifact is `CoinRush-1.0.0-1-windows-x86_64.zip`, `kind == "zip"`, `signing == Signing::NotNeeded`, containing `CoinRush-1.0.0-1-windows-x86_64/coin_rush.exe` and `CoinRush-1.0.0-1-windows-x86_64/version.json` with `{"version":"1.0.0","build":1,"target":"x86_64-pc-windows-msvc"}`.

`tests/windows_videos.rs`:
- `clips_from_assets_json_are_packaged_beside_the_windows_exe`: creates a sample game with `assets.json` referencing `videos/intro.ogv`, runs mock `Windows::build`, opens the resulting `.zip`, and asserts `CoinRush-1.0.0-1-windows-x86_64/videos/intro.ogv` has exact bytes.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p build_windows --test windows_builder --test windows_videos`
Expected: FAIL to compile (`Windows`, `Tools` missing).

- [ ] **Step 3: Implement `crates/build_windows/src/tools.rs` and `crates/build_windows/src/lib.rs`**

- `tools.rs`:
  - `Tools::default()` sets `host_os: std::env::consts::OS`, `cargo: env::var_os("CARGO").unwrap_or("cargo")`, `cargo_xwin: "cargo-xwin"`, `llvm_bin: discover_llvm_bin()`, `target_installed: None`.
  - `discover_llvm_bin()` checks `PATH` first for both `lld-link` and `clang-cl` (with `.exe` on Windows), then falls back to `/opt/homebrew/opt/llvm/bin` and `/usr/local/opt/llvm/bin`.
  - Helper `has_program(path)` checks `path.is_file()` when containing a separator, else `builders::tools::on_path` (checking `.exe` on Windows too).
  - Helper `rustflags_env_key(target)` (`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS`) and `merged_rustflags(existing: Option<&str>, console: bool, static_crt: bool) -> Option<String>`.
  - Helper `prepend_path(dir: &Path, current: Option<OsString>) -> OsString` using `std::env::join_paths`.
  - Helper `build_exe(tools, game, target, console, static_crt) -> Result<PathBuf>` parsing Cargo `--message-format=json-render-diagnostics` `compiler-artifact` (`executable`) with fallback to `target/<target>/release/<package>.exe`.
- `lib.rs`:
  - Parses `windows_targets` (default `["x86_64-pc-windows-msvc"]`, allowed `"x86_64-pc-windows-msvc"`, `"aarch64-pc-windows-msvc"`), `windows_console` (default `false`), `windows_crt` (`"static"` default, or `"dynamic"`).
  - Implements `Builder for Windows` (`platform() -> "windows"`, `needs`, `prepare`, `build`).
  - Stages videos via `devtools::assets::copy_videos_in` into a unique temp directory (cleaned up via drop guard) or reads directly from `devtools::assets::video_files_in(&game.dir)` and adds `videos/<rel>` entries into `ZipEntry` list alongside `<package>.exe` and `version.json`.

- [ ] **Step 4: Run tests, clippy, and `--no-default-features` check**

Run: `cargo test -p build_windows && cargo clippy -p build_windows --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/build_windows/
git commit -m "[BW-2] Implement build_windows Builder with cargo-xwin, LLVM discovery, GUI subsystem, and static CRT"
```

---

### Task 3: `build_linux` Crate Scaffold and Deterministic Pure-Rust `.tar.gz` Writer

**Files:**
- Create: `crates/build_linux/Cargo.toml`
- Create: `crates/build_linux/src/archive.rs`
- Create: `crates/build_linux/src/lib.rs` (initial module export)
- Test: `crates/build_linux/tests/archive.rs`

**Interfaces:**
- Produces:
  - `pub struct build_linux::archive::TarEntry { pub path: String, pub bytes: Vec<u8>, pub mode: u32 }`
  - `pub fn build_linux::archive::write_tar_gz(dest: &std::path::Path, entries: &[TarEntry]) -> anyhow::Result<()>`

- [ ] **Step 1: Create `crates/build_linux/Cargo.toml` and write failing test `crates/build_linux/tests/archive.rs`**

`Cargo.toml` matches `build_windows/Cargo.toml` (`anyhow`, `builders`, `devtools`, `miniz_oxide`, `serde_json`, `[lints] workspace = true`).

`tests/archive.rs` verifies:
- `tar_gz_round_trips_executable_and_data_entries_deterministically`: writes executable (`mode: 0o755`), data (`mode: 0o644`), and 0-byte empty file in unsorted order; verifies RFC 1952 gzip magic (`1f 8b 08`), inflates raw deflate payload, verifies CRC32 & ISIZE trailer, parses 512-byte USTAR blocks (`ustar\0` + `00`), verifies header checksum, verifies exact mode `0o755` on binary and `0o644` on data, verifies sorted order, verifies mtime/uid/gid = 0, and verifies two calls produce byte-identical `.tar.gz` files.
- `tar_gz_splits_long_paths_across_ustar_prefix_and_name`: verifies a path of ~160 bytes (e.g. `MyGame-1.0.0-1-linux-x86_64/videos/chapter_one/.../cutscene.ogv`) splits cleanly into USTAR `prefix` (bytes 345..500) + `name` (bytes 0..100) and reconstructs to the exact path (Review Focus #3).
- `tar_gz_rejects_invalid_or_unsplittable_paths`: asserts empty path, leading `/`, `..`, duplicate path, or >255-byte unsplittable path returns `Err`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p build_linux --test archive`
Expected: FAIL to compile (`archive` module missing).

- [ ] **Step 3: Implement `crates/build_linux/src/archive.rs` and expose `pub mod archive;` in `crates/build_linux/src/lib.rs`**

`src/lib.rs` starts with `#![forbid(unsafe_code)]`.
`src/archive.rs`:
- Pure-Rust IEEE CRC32 + RFC 1952 gzip framing (`1f 8b 08 00`, mtime `0`, xfl `0`, OS `3` Unix, `miniz_oxide::deflate::compress_to_vec(&tar, 6)`, LE CRC32, LE `tar.len() as u32`).
- USTAR 512-byte header writer: splits paths > 100 bytes at a `/` boundary where `prefix.len() <= 155` and `name.len() <= 100`, writes octal mode/uid/gid/size/mtime, typeflag `'0'`, magic `"ustar\0"`, version `"00"`, computes unsigned byte-sum checksum over header with checksum field spaces, pads data to 512-byte blocks, terminates with two 512-byte zero blocks.

- [ ] **Step 4: Run tests and clippy**

Run: `cargo test -p build_linux && cargo clippy -p build_linux --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/build_linux/Cargo.toml crates/build_linux/src/ crates/build_linux/tests/archive.rs
git commit -m "[BL-1] Add build_linux crate and deterministic pure-Rust tar.gz archive writer"
```

---

### Task 4: `build_linux` ABI-Versioned Link-Stub Sysroot (`libasound.so.2` and `libudev.so.1`)

**Files:**
- Create: `crates/build_linux/assets/alsa.sym`
- Create: `crates/build_linux/assets/udev.sym`
- Create: `crates/build_linux/src/sysroot.rs`
- Modify: `crates/build_linux/src/lib.rs` (expose `pub mod sysroot;`)
- Test: `crates/build_linux/tests/sysroot.rs`

**Interfaces:**
- Produces:
  - `pub struct build_linux::sysroot::Sysroot { pub root: PathBuf, pub lib_dir: PathBuf, pub pkgconfig_dir: PathBuf }`
  - `pub fn build_linux::sysroot::render_stub_c(table: &str) -> anyhow::Result<String>`
  - `pub fn build_linux::sysroot::render_version_script(table: &str) -> anyhow::Result<String>`
  - `pub fn build_linux::sysroot::ensure(target_dir: &Path, target: &str, zig: &Path) -> anyhow::Result<Sysroot>`

- [ ] **Step 1: Author `crates/build_linux/assets/alsa.sym` and `crates/build_linux/assets/udev.sym`, and write failing test `crates/build_linux/tests/sysroot.rs`**

Symbol table format (plain text, comments `#`, blank lines ignored):
```text
# <ELF version tag> <symbol name>
ALSA_0.9 snd_pcm_open
ALSA_0.9.0rc4 snd_pcm_hw_params_set_rate_near
...
```
Authoritative symbol extraction:
- `alsa.sym` covers every `snd_*` function referenced by `alsa-sys v0.4.0` / `alsa v0.11.0`, tagged with its exact upstream `alsa-lib` ELF symbol version (`ALSA_0.9`, `ALSA_0.9.0rc4`, `ALSA_0.9.0rc8`, `ALSA_0.9.0rc12`, `ALSA_0.9.5`, `ALSA_0.9.7`, `ALSA_1.1.6`, `ALSA_1.2.6`) — specifically ensuring all `ALSA_0.9.0rc4` functions (such as `snd_pcm_hw_params_set_*_near`, `snd_pcm_hw_params_get_*`, `snd_pcm_sw_params_get_*`) carry their `ALSA_0.9.0rc4` default version tag (`@@ALSA_0.9.0rc4`)!
- `udev.sym` covers every `udev_*` function in `libudev-sys v0.1.4`, tagged with its exact upstream systemd/libudev ELF symbol version (`LIBUDEV_183`, `LIBUDEV_189`, `LIBUDEV_196`, `LIBUDEV_199`, `LIBUDEV_215`, `LIBUDEV_247`).

`tests/sysroot.rs` verifies:
- `alsa_and_udev_symbol_tables_render_valid_c_and_gnu_version_scripts`: asserts `render_version_script` emits `ALSA_0.9 { global: ... };`, `ALSA_0.9.0rc4 { global: ... snd_pcm_hw_params_set_rate_near; ... } ALSA_0.9;`, and `LIBUDEV_183 { global: ... udev_new; ... };`, and `render_stub_c` emits valid C stub definitions for every symbol.
- `ensure_invokes_zig_cc_writes_pc_files_copies_sonames_and_skips_when_cached`: uses a mock `zig` script that records invocations and writes dummy `.so.2` / `.so.1` files; asserts `ensure`:
  - runs `zig cc -target x86_64-linux-gnu -shared -Wl,--soname=libasound.so.2 -Wl,--version-script=...` and `libudev.so.1`;
  - creates regular file copies `libasound.so` and `libudev.so` (not symlinks);
  - writes `pkgconfig/alsa.pc` and `pkgconfig/libudev.pc` with forward-slash `-L` paths;
  - on a second `ensure` call, hits the content-hash cache stamp and does NOT invoke `zig` again.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p build_linux --test sysroot`
Expected: FAIL to compile (`sysroot` module missing).

- [ ] **Step 3: Implement `crates/build_linux/src/sysroot.rs`**

- Embeds `assets/alsa.sym` and `assets/udev.sym` via `include_str!`.
- `render_stub_c`: emits `void <sym>(void) {}\n` for each unique symbol.
- `render_version_script`: groups symbols by version tag in declared order (inheriting from the previous version node, e.g. `ALSA_0.9.0rc4 { ... } ALSA_0.9;`), plus `local: *;` on the base version node so only the declared symbols are exported.
- `ensure`: computes a deterministic stamp (FNV-1a / hex digest of target + `alsa.sym` + `udev.sym`), stores under `<target_dir>/linterna-linux-sysroot/<target>/`, compiles both `.so`s via `zig cc` when stamp differs or `.so` files are missing, copies `libasound.so.2` -> `libasound.so` and `libudev.so.1` -> `libudev.so`, writes `alsa.pc` (`Version: 1.2.8`) and `libudev.pc` (`Version: 252`), then writes the stamp last.

- [ ] **Step 4: Run tests and clippy**

Run: `cargo test -p build_linux && cargo clippy -p build_linux --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/build_linux/assets/ crates/build_linux/src/ crates/build_linux/tests/sysroot.rs
git commit -m "[BL-2] Add ABI-versioned libasound and libudev link-stub sysroot generator"
```

---

### Task 5: `build_linux` Builder (`needs`, `prepare`, `build`, Native vs Zig Mode, `PKG_CONFIG_*` Isolation)

**Files:**
- Create: `crates/build_linux/src/tools.rs`
- Modify: `crates/build_linux/src/lib.rs`
- Test: `crates/build_linux/tests/linux_builder.rs`
- Test: `crates/build_linux/tests/linux_videos.rs`

**Interfaces:**
- Consumes: `crate::archive::{TarEntry, write_tar_gz}`, `crate::sysroot`, `builders::{Artifact, Builder, GameInfo, Need, Release, Signing, tools}`, `devtools::assets::copy_videos_in`
- Produces:
  - `pub struct build_linux::Tools { pub host_os: &'static str, pub host_arch: &'static str, pub cargo: PathBuf, pub zig: PathBuf, pub cargo_zigbuild: PathBuf, pub pkg_config: Option<PathBuf>, pub target_installed: Option<fn(&Path, &str) -> bool> }` (`Default`)
  - `pub struct build_linux::Linux` (`Default`, `pub fn with_tools(tools: Tools) -> Linux`, `impl Builder for Linux`)

- [ ] **Step 1: Write failing tests `crates/build_linux/tests/linux_builder.rs` and `crates/build_linux/tests/linux_videos.rs`**

`tests/linux_builder.rs`:
- `the_linux_builder_conforms`: runs `builders::conformance::check(&Linux::with_tools(...), &game)`.
- `cross_host_needs_checks_target_zig_cargo_zigbuild_and_pkg_config`: on `host_os = "macos"` with missing tools/target, asserts `needs()` returns all 4 actionable `Need`s without touching files.
- `native_linux_without_zig_checks_system_alsa_and_udev_when_glibc_unset`: on `host_os = "linux"`, `host_arch = "x86_64"`, without `zig`/`cargo-zigbuild` and without `linux_glibc` in manifest, asserts `needs()` falls back to Native Linux mode (uses `pkg-config --exists alsa` / `libudev`, does NOT demand `zig`).
- `explicit_linux_glibc_on_native_linux_requires_zig_mode`: on `host_os = "linux"`, `host_arch = "x86_64"`, with `linux_glibc = "2.28"` explicitly set in `[package.metadata.linterna]` and without `zig`, asserts `needs()` reports `zig` and `cargo-zigbuild` instead of silently falling back (Review Focus #4).
- `invalid_metadata_is_refused_in_needs_and_prepare`: tests bad `linux_targets`, malformed `linux_glibc` (`"abc"`, `"2.16"` below `2.17`).
- `zig_cross_build_isolates_pkg_config_and_packages_tar_gz_with_version_and_0755_mode`: uses mock `cargo` and `zig` scripts with hostile `PKG_CONFIG_PATH=/host/bad` and `PKG_CONFIG_SYSROOT_DIR=/host/bad` in the environment; verifies:
  - `cargo zigbuild --locked --release -p coin_rush --bin coin_rush --target x86_64-unknown-linux-gnu.2.28 --message-format=json-render-diagnostics` was invoked;
  - `PKG_CONFIG_ALLOW_CROSS=1` and `PKG_CONFIG_LIBDIR_x86_64_unknown_linux_gnu` point to the stub `pkgconfig` dir, while `PKG_CONFIG_PATH` and `PKG_CONFIG_SYSROOT_DIR` are removed (Review Focus #2);
  - Artifact is `CoinRush-1.0.0-1-linux-x86_64.tar.gz`, `kind == "tar.gz"`, `signing == Signing::NotNeeded`, containing `CoinRush-1.0.0-1-linux-x86_64/coin_rush` with mode `0o755` and `version.json` with `{"version":"1.0.0","build":1,"target":"x86_64-unknown-linux-gnu"}`.

`tests/linux_videos.rs`:
- `clips_from_assets_json_are_packaged_beside_the_linux_binary`: creates a sample game with `assets.json` referencing `videos/intro.ogv`, runs mock `Linux::build`, decompresses the `.tar.gz`, and asserts `CoinRush-1.0.0-1-linux-x86_64/videos/intro.ogv` has mode `0o644` and exact bytes.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p build_linux --test linux_builder --test linux_videos`
Expected: FAIL to compile (`Linux`, `Tools` missing).

- [ ] **Step 3: Implement `crates/build_linux/src/tools.rs` and `crates/build_linux/src/lib.rs`**

- `tools.rs`:
  - `Tools::default()` sets `host_os: std::env::consts::OS`, `host_arch: std::env::consts::ARCH`, `cargo`, `zig: "zig"`, `cargo_zigbuild: "cargo-zigbuild"`, `pkg_config: discover_pkg_config()` (checks `pkg-config`, then `pkgconf`), `target_installed: None`.
  - Mode selection helper `use_zig_mode(tools, target, explicit_glibc) -> bool` implementing the exact spec predicate.
  - `build_binary(tools, game, target, glibc, zig_mode) -> Result<PathBuf>` setting isolated `PKG_CONFIG_*` env vars in Zig mode and parsing Cargo's `compiler-artifact` JSON output (fallback to `target/<target>/release/<package>`).
- `lib.rs`:
  - Parses `linux_targets` (default `["x86_64-unknown-linux-gnu"]`, allowed `"x86_64-unknown-linux-gnu"`, `"aarch64-unknown-linux-gnu"`) and `linux_glibc` (optional `<major>.<minor>`, minimum `2.17`, default `"2.28"`).
  - Implements `Builder for Linux` (`platform() -> "linux"`, `needs`, `prepare`, `build`).

- [ ] **Step 4: Run tests and clippy**

Run: `cargo test -p build_linux && cargo clippy -p build_linux --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/build_linux/
git commit -m "[BL-3] Implement build_linux Builder with cargo-zigbuild, native fallback, and PKG_CONFIG isolation"
```

---

### Task 6: Register `build_linux` and `build_windows` in `xtask` and Update Release Docs

**Files:**
- Modify: `xtask/Cargo.toml`
- Modify: `xtask/src/lib.rs`
- Modify: `xtask/tests/release_platforms.rs` *(protected test edit — requires `--allow-protected-edits xtask/tests/release_platforms.rs` at gate time)*
- Create: `xtask/tests/release_desktop_platforms.rs`
- Modify: `xtask/tests/suite/main.rs` *(add `release_desktop_platforms` module entry per `PROCESS.md` 6.1i)*
- Modify: `docs/release.md`
- Modify: `docs/site/platforms/releasing.md`

**Interfaces:**
- Consumes: `build_linux::Linux`, `build_windows::Windows`
- Produces: `xtask::platform_builders()` returning `["web", "ios", "mac", "android", "linux", "windows"]`

- [ ] **Step 1: Write failing test `xtask/tests/release_desktop_platforms.rs` and update `xtask/tests/release_platforms.rs` + `xtask/tests/suite/main.rs`**

`xtask/tests/release_desktop_platforms.rs` asserts:
- `platform_builders().choose(&["linux".into(), "windows".into()])` succeeds and returns `["linux", "windows"]`.
`xtask/tests/release_platforms.rs` updates the default list assertion to `["web", "ios", "mac", "android", "linux", "windows"]`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p xtask --test xtask_tests -- release_desktop_platforms`
Expected: FAIL (`linux` / `windows` not registered).

- [ ] **Step 3: Wire `build_linux` and `build_windows` into `xtask/Cargo.toml` and `xtask/src/lib.rs`, and update `docs/release.md` & `docs/site/platforms/releasing.md`**

- `xtask/Cargo.toml`: add `build_linux = { path = "../crates/build_linux" }` and `build_windows = { path = "../crates/build_windows" }`.
- `xtask/src/lib.rs`: add `.with(build_linux::Linux::default())` and `.with(build_windows::Windows::default())` to `platform_builders()`.
- `docs/release.md` & `docs/site/platforms/releasing.md`: add `linux` and `windows` to the platform table, describe one-time cross-compiler setup (`zig` + `cargo-zigbuild` + `pkg-config` for Linux; `cargo-xwin` + LLVM `lld-link`/`clang-cl` for Windows), and document `linux_targets`, `linux_glibc`, `windows_targets`, `windows_console`, and `windows_crt`.

- [ ] **Step 4: Run verification suite**

Run:
```bash
cargo test -p builders -p build_web -p build_apple -p build_android -p build_linux -p build_windows
cargo test -p xtask --test xtask_tests -- release_
cargo clippy -p builders -p build_linux -p build_windows -p xtask --all-targets -- -D warnings
cargo fmt --check
```
Expected: ALL PASS, 0 warnings, clean formatting.

- [ ] **Step 5: Commit**

```bash
git add xtask/ docs/release.md docs/site/platforms/releasing.md
git commit -m "[BX-1] Register build_linux and build_windows in xtask and document desktop releases"
```

---

### Task 7: Final Verification & Gate Readiness Audit

**Files:**
- Inspect all changed files in `crates/build_linux`, `crates/build_windows`, `xtask`, `docs`

- [ ] **Step 1: Verify workspace static-gate invariants**

Run:
- `cargo fmt --check`
- `cargo clippy -p builders -p build_linux -p build_windows -p xtask --all-targets -- -D warnings`
- `cargo test -p builders -p build_web -p build_apple -p build_android -p build_linux -p build_windows`
- `cargo test -p xtask --test xtask_tests -- release_`
- Verify `#![forbid(unsafe_code)]`, zero `#[cfg(test)]` in `src/`, approved crates only, unique temp paths in all test files, and per-commit changed source line counts <= 300.
- Run `cargo xtask release starter --platform linux,windows --check` to verify real CLI output and actionable `Need` messages on this Mac.
