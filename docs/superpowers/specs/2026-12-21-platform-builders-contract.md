# Linterna platform builders contract (PB)

## Purpose and scope

One command, `cargo xtask release <game>`, builds a game for every platform its repository has a builder for, at one version and one build number. Each platform is a **builder**: a separate crate that implements one trait. The engine never lists platforms, so a builder for another system (Windows, Linux, a console under a closed SDK, an old computer) lives in its author's own repository and is added with one line.

Outside this contract: uploading to stores (undecided), purchases and accounts (their own design; rule 12 leaves room for their settings), and the runtime side of a new platform, which is named under "What a builder does not do" and needs its own contract.

## Current path (checked 2026-12-21 on `develop` 0d2e218)

- Web: `devtools::web` builds any package's wasm module, but `cargo xtask web` knows four engine games by name, and any other game needs a hand-written `<game>_web` crate. Its output carries no version.
- Mac: `cargo xtask bundle --target mac` packages Pong or Lantern from the engine's own binary, at the engine's version, unsigned.
- iOS: `devtools::ios_xcode` writes an Xcode project for any game. Nothing archives or exports it for the App Store. The build number is `ios_build`.
- Android: `devtools::android` writes a Gradle project for any game and builds an `.aab`, signed when `signing.properties` exists. The build number is `android_version_code`, raised separately from `ios_build`.
- The four share no interface: `xtask/src/main.rs` calls each one by name.
- The engine already has the pattern this needs. `cloud_saves` holds a trait, `CloudBackend`, with conformance tests, and `cloud_http` is one adapter in its own crate; `netplay::Transport`, `audio::AudioBackend` and `goals::Executor` are the same shape. `app::Catalog` is how a game repository's `xtask` adds its own games.

## Crate ownership

| Crate | Owns | Depends on |
| --- | --- | --- |
| `builders` (new) | `Builder`, `GameInfo`, `Release`, `Need`, `Artifact`, `Builders`, the release driver, the version bump, `builders::conformance` | no engine crate: `anyhow`, `clap`, `serde`, `serde_json` |
| `build_web`, `build_apple` (Mac and iOS), `build_android` (new) | One platform family each | `builders`, `devtools` |
| `devtools` | The existing generators, unchanged, so its frozen tests and every game's `xtask` keep working | as now |
| `xtask` | Registers the four builders and adds the `release` command | the crates above |

Each new crate needs `--allow-new-member` at the gate. There are no new outside dependencies.

## Contract seam

```rust
pub trait Builder {
    /// The name used by `--platform` and the output folder: lowercase, such as `web`, `ios` or `switch`.
    fn platform(&self) -> &str;
    /// Everything missing on this machine, each with how to fix it. Builds nothing and changes nothing.
    fn needs(&self, game: &GameInfo, release: &Release) -> Vec<Need>;
    /// Creates or refreshes the platform's project in the game's repository. Running it twice changes nothing.
    fn prepare(&self, game: &GameInfo, release: &Release) -> anyhow::Result<()>;
    /// Builds into `out`, an empty folder, and returns what it made.
    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> anyhow::Result<Vec<Artifact>>;
}
```

`GameInfo` is the package's name, display name, manifest folder, repository root, orientation and its `[package.metadata.linterna]` table as JSON, so a builder can define its own keys. `Release` is the version, the build number and whether signing is off. `Need` is a sentence and a fix. `Artifact` is a file or folder under `out`, its kind and whether it is signed.

A game's `xtask` adds a builder from any crate:

```rust
builders::main(Builders::new().with(build_web::Web).with(build_apple::Ios).with(their_switch::Switch))
```

## Rules

1. The version is the package's `version`. No builder takes one from anywhere else.
2. The build number is one number for every platform. `--bump <patch|minor|major|x.y.z>` sets the version and writes `ios_build` and `android_version_code` to one more than the higher of the two. A release refuses to start while they differ. Existing readers of both keys keep working.
3. A game that inherits its workspace's version gets its own `version` on its first bump, so releasing a game never changes the engine's version.
4. Every selected builder's `needs` runs before any `prepare` or `build`, and all missing things are reported together.
5. A release is all or nothing. Builders write to a staging folder, which becomes `dist/release/<Name>/<version>-<build>/` only when every selected builder succeeded.
6. `--platform web,ios` narrows a release on purpose. A platform is never skipped silently.
7. `release.json` in the output records the version, build number, commit, whether the tree had uncommitted changes, and each artifact with its platform and whether it is signed.
8. Artifacts must be signed unless `--unsigned` is given, and then `release.json` says so.
9. A builder never asks for, prints or stores a credential. It uses what the machine already has: the Xcode account and the untracked `Config/Local.xcconfig`, or the untracked `signing.properties`. A missing one is a `Need`.
10. A release uploads nothing and makes no commit or tag.
11. Two builders with the same `platform` name are an error when they are registered.
12. Store settings live with the builder that needs them: entitlements and the StoreKit configuration in `build_apple`'s projects, the Play Billing permission and dependency in `build_android`'s. The purchases design decides the keys a game sets; builders read them from `GameInfo`'s metadata.
13. A builder crate needs only `builders`. It may live in a private repository, and nothing in this repository names it.

## What a builder does not do

A builder packages a game that already compiles and runs on the target. A new system has two halves:

| Half | What it provides | State |
| --- | --- | --- |
| Builder | Tool checks, a project, a packaged and signed file | This contract |
| Runtime port | A main loop with a drawing surface, a renderer, audio, input, saves and a clock | Audio (`AudioBackend`), input (`InputBackend`) and saves (`SaveStore`) are traits today. The window loop in `runtime` is written on `winit` and the renderer on `wgpu`, so those two are not pluggable yet |

So Linux and Windows need only a builder in principle, because Rust, `winit` and `wgpu` support them (nothing is tested on Windows yet). Switch and Xbox also need a runtime port, plus the console maker's own SDK and Rust target. Older systems need a runtime port and a compiler for that processor, and the engine uses Rust's full standard library, which most of them lack. A runtime port can start from a game built without the `window` feature, which is simulation only, and draw the `DrawList` that `Game::draw` fills. That contract is separate work.

## Conformance tests

`builders::conformance::check(&dyn Builder)` is for every builder, in this repository or not. It makes a small game in a temporary repository and asserts that:

1. `platform` is a valid name.
2. `needs` changes no file.
3. `prepare` twice leaves the same files as once.
4. No written file holds a value from the game's signing files.
5. When `needs` is empty, `build` with `--unsigned` returns artifacts that exist under `out` and carry the release's version.

The driver's own tests use fake builders to show rules 2 to 8 and 11.

## Steps

1. `builders`: the trait, the types and registration.
2. The shared version and `--bump`.
3. The driver: needs, staging, `release.json`.
4. `build_web`, with a generated web crate for a game that has none of its own.
5. `build_android` over `devtools::android`.
6. `build_apple`: iOS archive and export, then the Mac project.
7. `cargo xtask release`, the conformance kit, the guide's "Write a builder" page and the changelog.

Linux and Windows builders are the natural next two and prove that a builder outside the first set works.
