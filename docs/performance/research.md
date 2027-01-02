# Performance research for animated crowds

[Measurements](crowd.md) · [Implementation review](lint.md)

The new opaque instancing path removes most command overhead in the one-part fixture. At full detail it sends 18.48 million triangles for 1,024 rigs at 720 × 720. At that resolution each grid cell is just 22.5 pixels wide. The next experiments should address vertex work, real multi-part models and offscreen actors. The following are hypotheses except where the chart records a local measurement.

## Priorities

1. **Reduce geometry before skinning.** The engine already chooses LODs for packed parts and has a cluster path for static geometry. The [generated rig experiment](crowd.md#screen-size-detail-for-generated-rigs) now bakes alternate indices within identical skin weights and selects them by projected size. Next measure silhouettes, UV seams, normals and joint deformation across extreme poses. Use projected error to select detail, with hysteresis to prevent flicker. Test dense and distant crowds separately. The [meshoptimizer simplification guide](https://github.com/zeux/meshoptimizer/blob/master/README.md#simplification) describes attribute-aware simplification and vertex-fetch optimization. Treat joint IDs as discrete and compare deformed positions across representative poses.
2. **Group multi-part characters and cull on the GPU.** Today a sequence of body, armor, body, armor cannot form adjacent runs. Try a compact visible-index buffer per compatible opaque part, preserving tie order where fragments overlap. Compare CPU bucketing with compute compaction and indirect draws. Evaluate two-phase occlusion with moving cameras, disocclusion, shadows and an all-visible control. [Bevy's GPU-driven rendering and occlusion work](https://bevy.org/news/bevy-0-16/) documents the extra overhead and visibility risks. Our [posed bounds](../../crates/render_core/src/view3d.rs) already address a problem described in [Bevy 0.19](https://bevy.org/news/bevy-0-19/). Preserve conservative animated bounds.
3. **Budget deformation by reuse.** [GDC 2026's All Rays Lead to Rome](https://media.gdcvault.com/gdc2026/Slides/Scherzinger_Aaron_AllRaysLeadToRome.pdf#page=54) describes evaluating bone transforms on the GPU and skinning vertices at draw time to constrain memory. Our shader already skins vertices, but CPU transforms feed it. Try GPU sampling only for visual animation. Keep collision, sockets and deterministic gameplay on the existing fixed-point path. Separately test caching deformed vertices only for poses repeated across instances or multiple passes. Cap bytes per view, key by pose, mesh, LOD and morph state, and compare total GPU time and bandwidth against recomputing. Use [Metal bandwidth counters](https://developer.apple.com/documentation/xcode/measuring-the-gpus-use-of-memory-bandwidth) to catch extra traffic.
4. **Try finer visibility on capable GPUs.** [Apple's Metal mesh shader presentation](https://developer.apple.com/videos/play/wwdc2022/10162/) explains meshlet-level culling. First benchmark conservative per-cluster deformation bounds and ordinary indexed draws. A dedicated mesh shader path would require verifying backend and device support. Keep the portable path for devices that cannot run it.
5. **Train Rust builds on representative games.** The [rustc PGO guide](https://doc.rust-lang.org/rustc/profile-guided-optimization.html) explains how runtime profiles guide code layout, inlining and register allocation. The local experiment improved CPU medians by 9.1–18.7% on its own training fixture. Before changing release builds, train on varied games and measure independent replays, tail latency, memory and binary size on each target.

## Reproducing the compiler experiment

Use a host with the matching Rust `llvm-tools-preview` component. Run from the repository root. This isolates build products and leaves normal Cargo profiles untouched.

```sh
(
  set -eu
  dir=$(mktemp -d)
  echo "Experiment directory $dir"
  export CARGO_TARGET_DIR="$dir/build"
  host=$(rustc -vV | sed -n 's/host: //p')
  prof="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-profdata"
  exe="$CARGO_TARGET_DIR/$host/release/examples/crowd_cpu"
  mkdir "$dir/profiles"
  RUSTFLAGS="-Cprofile-generate=$dir/profiles" cargo build --locked --release --target "$host" -p skel3d --example crowd_cpu
  "$exe" > "$dir/training.csv"
  "$prof" merge -o "$dir/train.profdata" "$dir/profiles"
  RUSTFLAGS="-Cprofile-use=$dir/train.profdata" cargo build --locked --release --target "$host" -p skel3d --example crowd_cpu
  cp "$exe" "$dir/profiled"
  RUSTFLAGS="" cargo build --locked --release --target "$host" -p skel3d --example crowd_cpu
  for mode in default profiled profiled default default profiled; do
    echo "$mode"
    if [ "$mode" = default ]; then "$exe"; else "$dir/profiled"; fi
  done
)
```
