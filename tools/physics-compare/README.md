# Headless 2D physics comparison

Run on macOS arm64 with Godot 4.7.2 and the release templates installed. Use the same harness for both Rust builds. To measure a parent without the harness, copy this folder into its tools directory first. In the candidate checkout from the repository root run

```sh
run=$(mktemp -d)
cargo build --release --locked --manifest-path tools/physics-compare/Cargo.toml
cp tools/physics-compare/target/release/linterna-physics-comparison "$run/candidate"
# Build the same harness against the previous checkout and copy that executable to "$run/parent".
unzip -p "$HOME/Library/Application Support/Godot/export_templates/4.7.2.stable/macos.zip" '*/MacOS/godot_macos_release.universal' > "$run/godot"
chmod +x "$run/godot"
godot --headless --path tools/physics-compare/project --export-pack macOS "$run/godot.pck"
script="$PWD/tools/physics-compare/compare.py"
(cd "$run" && python3 "$script" .)
```

Eight groups rotate process order. Each process runs 30 warmup ticks and 120 timed ticks at 60 Hz. The Rust setup also takes one command insertion step. Both fixtures check all final positions. Separated dynamic boxes have unit mass, unit half extents and unit horizontal velocity. Gravity, sleep and CCD are disabled. This isolates movement and broad phase without contacts. The Godot interval includes its headless loop. Linterna times only the fixed-point physics call. Peak RSS from wait4 covers the whole process and executable sizes compare a universal Godot runtime to a single-architecture Rust probe. Neither represents a shipped game. Local background jobs may affect timing. The Rust and Godot fixtures can also run 3D directly with arguments 3 and the count.

For a separate workload, pass `varied` after the output directory to run alternating boxes at 1 and 7/8 units per second. Use a fresh directory per workload. The mean, p99 and slowest tick include any broad-phase refreshes during measurement. The 30 warmup ticks are excluded.

## Contacts, gravity, rotation and churn

Use the pack build above with the updated Godot project. Build the Rust probes with `--bin dynamic` and copy the resulting `target/release/dynamic` from each harness to the run folder as parent and candidate. From the run folder use Python 3.11+ on macOS.

```sh
python3 "$script_dir/dynamic.py" runs.csv ./parent ./candidate contacts gravity rotate churn
```

Set script_dir to this directory. Substitute a dash for the candidate to measure the baseline alone. The script checks SHA-256 of snapshots plus tick results for every step before timing both Rust builds. Godot uses direct server calls. The 1,024 unit-half-extent boxes are spaced four units horizontally and six vertically. Gravity is 10 units/s² along positive Y, rotation is ⅛ turn/s, and churn removes and reinserts 16 boxes each tick with fresh IDs. Contacts are sustained against 16 flat platforms with sleeping disabled, not stacks or impacts. The activity field is minimum awake solver rows for Rust and minimum broad-phase pairs for Godot. These are independent checks, not equivalent counters. Both fixtures also check final poses. First-step timings follow insertion. The headless loop includes scripting and uses a microsecond clock. Reported results exclude initial loading.

Use `slide` for the same gravity and platforms with quarter-unit/s frictionless horizontal motion. Unlike stationary supports the positions change each tick. For the stationary case alone, `dynamic contacts --batch` times 100,000 additional calls together to resolve very fast cached steps.

## Direct 3D comparison

With the release pack, Godot executable and candidate in the run folder, use `python3 "$script" . 3d` there. This mode alternates two engines for eight groups at both 128 and 1,024 boxes. It uses the 3D displacement check for damped motion, with the same timing caveats as 2D. A parent executable is unnecessary.

Append `shuffled` after `3d` for the same scene with permuted body placement. Both engines place body i at slot 73 × i modulo count. This visits each slot once at counts 128 and 1,024. Every final X position is checked against its slot.
