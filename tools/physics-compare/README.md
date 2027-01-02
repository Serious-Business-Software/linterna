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
