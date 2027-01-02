# Handheld footprint checks

The standalone package keeps allocator instrumentation out of the engine. From this directory run

```sh
cargo build --release --locked
python3 footprint.py --host target/release/handheld-profile
python3 -m unittest
python3 footprint.py --package "Drop Line.pdx" --measure dropline.txt
python3 footprint.py --package game.apk
python3 footprint.py --package game.ipa
```

Use a native PDX and the matching output of the Playdate project's `cargo run -- measure dropline`. The device payload excludes simulator libraries. The recorded program, stack and heap figures come from the emulator build. Peak stack and heap are independent maxima. They are not a measurement of operating system pressure or a single simultaneous peak. ZIP, IPA, AAB and APK reports show exact archive size and the sum of the uncompressed member lengths. These differ from store downloads and device installations. Directory totals omit symlinks.

The host fixture drives Drop Line with seed 7, 60 warmup frames, then 1,200 frames with the crank moving nine degrees per frame. The display borrows changed rows and saves stay in memory. No simulator library is loaded. Each of eight fresh processes reports the same state, frame counts and allocator statistics or the check fails. Resident memory uses wait4 per process on macOS or Linux. Live bytes are sampled after frames starting at initialization and omit transient within-frame peaks. Allocated bytes count allocation requests and growth. Freed bytes count releases and shrinkage. Calls exclude warmup. The host binary includes instrumentation and should never be reported as the device executable.

Pass `--limits limits.json` with a JSON object mapping metric names to integer ceilings for that build and platform. Missing and over-budget metrics fail. Record separate limits per device, configuration and game. No hardware budgets are assumed.

## Reproducing the first baseline

Use an isolated checkout of the private Playdate builder at b389044d81caa01c3ddbfb125c4c1a7c245caeb1 with its SDK and QEMU prerequisites. Build and measure the pinned engine c49a3b4b8e3ea0ac033d932fbb3e9a14e32ec242, then repeat in a fresh copy with the engine at 00e58b544. For the latter, add a Cargo patch for the builder's local engine git URL, overriding handheld and dropline with paths to those crates. Run `cargo update -p dropline -p handheld` and verify `cargo tree -i handheld` uses the local crates. Run `cargo run -p try_out -- pack dropline` followed by `cargo run -p try_out -- measure dropline > dropline.txt`. Use the resulting try/Drop Line.pdx and text with the command above. The builder checks the emulated game against its reference recording. No SDK or private project files ship with the dashboard.
