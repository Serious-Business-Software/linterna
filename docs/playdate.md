# Releasing a game for Playdate

Linterna packages any game for the Playdate's 400x240 1-bit monochrome display and crank via `cargo xtask release <game> --platform playdate`.

## One-time setup

1. Install the official Playdate SDK from [play.date/dev](https://play.date/dev/) (or on macOS: `brew install --cask playdate-simulator`).
2. Either install it in the default `~/Developer/PlaydateSDK` location or set `PLAYDATE_SDK_PATH` to its folder.
3. Ensure a host C compiler (`cc`/`clang` on macOS and Linux, or `cl` on Windows) is available on `PATH`.
4. Provide the game's default JSON config at `<package>.json` beside its `Cargo.toml` (the same file used by `build_web`).

Verify everything on your machine without building:

```sh
cargo xtask release pong --platform playdate --check
```

## How it works

`build_playdate` writes a self-contained project under `playdate/<Name>/`:

- `rust/`: a generated `staticlib` wrapper crate depending on your game (with `default-features = false`) and `crates/playdate`, exporting C-ABI hooks (`linterna_pd_init`, `linterna_pd_update`, `linterna_pd_shutdown`).
- `c/pd_shim.c`: a small C shim compiled against `$PLAYDATE_SDK_PATH/C_API/pd_api.h` so it matches your installed Playdate SDK ABI without any `unsafe` code inside Linterna workspace crates.
- `source/pdxinfo`: bundle metadata (`name`, `author`, `description`, `bundleID`, `version`, `buildNumber`) refreshed on every release.

At runtime, `crates/playdate` renders the game through `port::CanvasRenderer<SoftCanvas>` at `400x240`, quantizes it into Playdate's 52-byte-stride 1-bit LCD buffer (`12,480` bytes), and maps the D-pad, A/B buttons, crank, and accelerometer into Linterna `Inputs`.

## Metadata keys under `[package.metadata.linterna]`

| Key | Default | Description |
|---|---|---|
| `playdate_game` | `<Name>` | Rust type implementing `Game` (e.g. `"Pong"`) |
| `playdate_features` | `[]` | Game crate features to enable with `default-features = false` |
| `playdate_dither` | `"bayer"` | 1-bit quantization mode: `"bayer"`, `"atkinson"`, or `"threshold"` |
| `playdate_threshold` | `128` | Cutoff luminance (`0..=255`) when `playdate_dither = "threshold"` |
| `playdate_crank` | `"vertical"` | Crank mapping: `"vertical"`, `"horizontal"`, `"aim"`, `"wheel"`, or `"off"` |
| `playdate_fps` | `50` | Playdate refresh rate (`1..=50`); simulation steps at `G::TICK_RATE` via fixed accumulator |
| `playdate_contrast` | `0` | Contrast adjustment (`-100..=100`) applied before 1-bit dithering |
| `playdate_invert` | `false` | Invert black and white output |
| `playdate_author` | `"Linterna"` | Author string written to `pdxinfo` |
| `playdate_description` | `<Display>` | Description written to `pdxinfo` |
| `playdate_bundle_id` | `dev.seriousbusiness.<pkg>` | Reverse-DNS `bundleID` written to `pdxinfo` |
| `playdate_target` | `"simulator"` | `"simulator"` builds a Playdate Simulator `.pdx` today; `"device"` awaits `no_std` core engine support |
