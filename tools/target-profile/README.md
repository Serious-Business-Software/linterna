# Drop Line target gate

Run here with Xcode, Rust targets listed in build.sh, wasm-bindgen 0.2.130,
Chrome and the Android NDK. For the private Playdate builder and matching PDX
and measure output see [handheld-profile](../handheld-profile/README.md).
Patch both engine crates to the revision being measured.

    export NDK_BIN="$HOME/Library/Android/sdk/ndk/27.2.12479018/toolchains/llvm/prebuilt/darwin-x86_64/bin"
    sh build.sh
    python3 bench.py --sim "$UDID" --pdx "Drop Line.pdx" --measure dropline.txt > report.json
    python3 bench.py --check report.json
    python3 -m unittest
    python3 dashboard.py report.json

Each browser or simulator run uses seed 7 and advances the crank nine degrees
per frame. Verify the final state and a rolling checksum of every picture.
Time Runner::frame excluding checksum and telemetry. This covers simulation and
drawing into a borrowed row sink, excluding physical display and input latency.
Report medians of nearest-rank run percentiles across eight fresh processes.
Chrome uses an isolated loopback page and performance.now. Clock precision
and load affect tails. Playdate uses a separate 4,600-frame recording with
instruction counts rounded to 10,000. They cannot predict FPS.

limits.json sets per-fixture ceilings with headroom for binary size and live
allocations. The 1 ms desktop browser and simulator p99 ceiling is a regression
alarm. Sampled live bytes omit transient peaks and platform overhead. Wasm
growth includes initialization. Compress JS and Wasm separately. Mobile sizes
cover stripped arm64 probes without app packaging, signing or store compression.
Use handheld-profile for APK and IPA totals.

Run python3 bench.py --limits hardware.json --check devices.json separately
with physical measurements. The 50 Hz and 60 Hz goals are provisional. Use
report.json format with one metrics object per hardware key. Android and iOS
must supply the same fixture state, pixels and counts as the simulator.
Record device, OS, thermal conditions and energy per frame alongside metrics
when instruments are available. No universal energy limit is assumed.
Missing targets fail the corresponding gate. Emulator data cannot substitute
for device evidence.

## Moving draw capacity

    sh scale.sh
    python3 scale.py --sim "$UDID" > scale.json

Build separately from the Drop Line artifact. At each level, move 4 by 4
black rectangles on a 400 by 240 display, rebuild the draw list and render
it for 20 warmup and 120 timed frames. Verify a rolling checksum of every
frame across all runs and both targets. The steady state budget permits no
allocations, 2 MiB of retained scene and renderer storage and 16.67 ms p99.
Require all levels through 2,048 to pass. Report the highest contiguous
passing level, capped at 8,192. This measures simple moving draws, excluding
physics, gameplay, display presentation and physical device overhead.

## Physical captures

    python3 device.py android_device --serial "$ANDROID_SERIAL" --label "$MODEL_OS_MODE" > android.json
    python3 device.py ios_device --jsonl metered.jsonl --label "$MODEL_OS_MODE" --max-uj "$LIMIT" > ios.json

The first command copies the arm64 probe into a unique temporary path on the
specified development device, runs it eight times and removes it. No root
access is needed. Use a physical device and check the model and thermal
state before recording. An emulator flag alone cannot establish provenance.

For other devices, export at least eight JSON lines, one per run, using the
metric names in hardware.json. For native mobile include the state and image
checksums and counts from the benchmark. Use identical metrics in each row.
For metered runs include integer energy_uj and metered_frames from the same
interval on every line. Take the median of per-run microjoules per frame.
Choose a ceiling from a matched device baseline, keeping display brightness,
refresh rate and power mode constant. The gate fails on missing meter inputs
when --max-uj is specified. Importing measurements does not measure a battery.

The default Drop Line input never presses A, exercising the animated title.
After 60 frames the Chrome and simulator budgets require zero allocation
requests, zero reallocations and zero requested bytes over 1,200 frames.
This ceiling does not cover startup, device logging or arbitrary games.

## Active fishing

    PROBE_FEATURES=fishing sh build.sh
    python3 bench.py --fishing --sim "$UDID" --pdx "Drop Line.pdx" --measure dropline.txt > active.json
    python3 bench.py --fishing --check active.json

The active fixture presses A on the second frame, turns nine degrees per
frame and reverses every 160 frames. Both directions matter because the
surface waves leave and reenter the view. The game has a separate state and
pixel checksum from the animated title. Keep the same Playdate recording.
Rebuild with plain sh build.sh to restore the title probe before measuring
the default budgets or deploying the Android probe.

The same zero-allocation ceiling now applies to the 1,200 measured fishing
frames. Both fixtures use limits.json. Passing the allocation checks alone
is insufficient because each fixture must also match its own checksums.
