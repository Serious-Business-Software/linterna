# 3D crowd performance

## GPU readback for sequences

One render texture and two staging buffers let the next draw start while the CPU collects the previous image. Single-frame captures still wait for their own result. Eight alternating pairs of 121 visible frames each at 720 × 720. Values are medians of run totals divided by delivered frames, including the final wait. This measures sequence throughput. It does not measure individual frame latency.

| Actors | ms per image | Change | CPU wait ms per image | Pairs faster |
|---|---|---|---|---|
| 100 | 2.749 → 1.577 | -42.6% | 1.669 → 0.491 | 8/8 |
| 1,000 | 8.481 → 6.921 | -18.4% | 6.797 → 5.279 | 8/8 |

Run `cargo run --release -p render --features crowd-profile --example crowd -- --readback`. The benchmark compares capture_frame and capture_frames in the same binary. Twelve untimed frames per size are compared pixel for pixel before timing. See [runs](readback-runs.csv).

## Cached bounds for hidden shared poses

[Dashboard](summary.html#shared-bounds) · [Runs](shared-bounds-runs.csv) · [Control](shared-bounds-base.jsonl) · [Candidate](shared-bounds-new.jsonl)

Compared with 0ee06714, the 10,000-actor case with eight shared poses now enters skin preparation eight times instead of 10,000. Both versions evaluate eight poses. Median packing took 1.508 → 0.997 ms (-33.9%). Median capture took 5.255 → 4.413 ms (-16.0%). Eight alternating pairs used the same long protocol below while other builds were active. All three scenes passed the unchanged 10% regression budget. Visible p99 increased 9.6%, close to that limit.

## Long tail and diagnostic results

[Dashboard](summary.html#tail) · [All 144 scene runs](tail-runs.csv) · [Diagnostic runs](diagnostic-runs.csv) · [Long control](cache-before.jsonl) · [Long candidate](cache-cached.jsonl)

Apple M4 Pro, 720 × 720 synchronous capture, release crowd example with crowd-profile and `--tail`. Each of three rounds alternated eight pairs of the original executable and a cumulative candidate. Each scene used 24 warmups and 401 timed frames per run. We report the median of the eight per-run percentiles, including the fifth slowest capture for p99. The older 41-frame p99 is a maximum. Compare within a round. Control latency varied substantially.

| Final comparison | Control ms | Candidate ms | Change |
|---|---:|---:|---:|
| 1,000 hidden, independent p95 | 3.216 | 1.296 | −59.7% |
| 1,000 hidden, independent p99 | 4.764 | 1.544 | −67.6% |
| 10,000 hidden, eight poses p99 | 4.248 | 3.444 | −18.9% |
| 1,000 visible, eight poses p99 | 2.840 | 2.447 | −13.8% |

1. [Control](tail-before.jsonl) and [early rejection](tail-after.jsonl). A conservative bound skips distant independent rigs before preparing skin uniforms. Sorted IDs use a forward merge. All three hidden alerts passed. Visible p99 increased 10.3%.
2. [Control](retest-before.jsonl) and [combined submission](retest-final.jsonl). The final camera and tone mapping share an encoder. Visible p95 rose 15.9%. In separate six-pair tests, batching consecutive compatible boxes reduced median object ID and wireframe captures by 45.6% and 70.6%. All six hashes matched. Alternating geometry retained its fallback. These steady-state times exclude initial pipeline creation.
3. Direct palette slots with full mesh and part checks reduced shared-pose lookup work. Visible packing fell from 200 to 159 µs against the original control. Independent hidden evaluations fell from 1,000 to zero. The full changes passed all three long scenes under the unchanged 10% tolerance. Hidden independent p99 still exceeded 1.5 times its median.

The [15-scene scan](crowd-scan.jsonl) was a single run for output checks and linter ranking. Both sampled image hashes, draw counts, visibility, triangles and upload bytes matched the original executable for every scene. The 128 quality rows matched rigged-quality.csv. These results measure synthetic captures including readback.

## Capture and crowd follow-up

[Interactive dashboard](summary.html) · [Raw crowd runs](followup-runs.csv) · [Final control](final-control.jsonl) · [Final candidate](final-current.jsonl) · [Primitive runs](primitive-runs.csv)

The original six alerts were two tail capture times and four readback waits. **All six now meet the unchanged historical limits.** The unchanged executable also passed all six in a fresh three-pair rerun. This means the original failures cannot confidently be attributed to code changes alone.

The [control](capture-control.jsonl) and [reuse-only](capture-reuse.jsonl) runs isolate one change. A capturer now retains a single GPU texture, view and readback buffer after a successful synchronous read. Size or format changes replace the slot. At 720 × 720 the texture and padded buffer have about 4.1 MiB of combined payload. Allocations plus reallocations fell by 19 per capture. The device wait still covers completion of queued GPU work and mapping.

The [next control](followup-control.jsonl) and [combined run](followup-current.jsonl) used 12 pairs. Bounding boxes merge bone endpoints before reconstructing centers, and orthographic views reuse the largest bone stretch for identical mesh and palette keys. An instance still applies its own scale. The final build also remembers the previous rig in a camera pass to avoid repeating a generated-mesh lookup. The final experiment compares all changes together against the original executable from this follow-up.

### Final paired captures in milliseconds

Eight pairs alternated which build went first. Each cell reports the median of the eight run statistics. As in the previous experiment, each run used eight warmups and 41 timed frames at 720 × 720 with profiling enabled on the M4 Pro. P99 is the slowest observation per run. Timings vary with machine load, so comparisons use each round’s own control. Both checksums, triangle counts, draw counts, visibility counts and upload bytes matched in all 15 scenes. This fixture uses synthetic rigged grids.

| Actors | View | Poses | Pack p50 | Capture p50 | Saved | Capture p95 | Capture p99 |
|---:|---|---:|---:|---:|---:|---:|---:|
| 100 | hidden | 8 | 0.025 → 0.022 | 1.176 → 0.864 | 26.5% | 2.691 → 1.335 | 3.354 → 2.963 |
| 100 | visible | 8 | 0.064 → 0.043 | 1.938 → 1.326 | 31.6% | 3.438 → 1.993 | 3.912 → 2.157 |
| 100 | hidden | 100 | 0.137 → 0.120 | 1.244 → 0.739 | 40.6% | 2.353 → 1.016 | 3.438 → 1.578 |
| 500 | hidden | 8 | 0.075 → 0.068 | 1.317 → 0.827 | 37.2% | 2.205 → 1.383 | 2.780 → 2.174 |
| 500 | visible | 8 | 0.232 → 0.122 | 2.382 → 1.546 | 35.1% | 3.191 → 2.155 | 3.981 → 2.669 |
| 500 | hidden | 500 | 0.700 → 0.569 | 2.232 → 1.679 | 24.8% | 3.655 → 3.472 | 4.358 → 3.872 |
| 1,000 | hidden | 8 | 0.140 → 0.131 | 1.743 → 1.148 | 34.1% | 2.711 → 2.109 | 4.359 → 2.561 |
| 1,000 | visible | 8 | 0.451 → 0.224 | 3.387 → 2.291 | 32.4% | 4.424 → 3.126 | 4.968 → 3.711 |
| 1,000 | hidden | 1,000 | 1.400 → 1.118 | 3.239 → 2.292 | 29.2% | 4.717 → 5.414 | 5.468 → 6.434 |
| 5,000 | hidden | 8 | 0.625 → 0.565 | 2.681 → 2.534 | 5.5% | 4.866 → 4.222 | 5.360 → 4.748 |
| 5,000 | visible | 8 | 2.108 → 1.015 | 7.380 → 5.609 | 24.0% | 9.579 → 7.720 | 11.014 → 8.528 |
| 5,000 | hidden | 5,000 | 7.103 → 5.952 | 10.376 → 9.021 | 13.1% | 15.744 → 13.919 | 19.241 → 18.271 |
| 10,000 | hidden | 8 | 1.275 → 1.159 | 4.104 → 3.664 | 10.7% | 7.716 → 8.351 | 9.567 → 10.840 |
| 10,000 | visible | 8 | 4.097 → 2.138 | 11.799 → 10.046 | 14.9% | 16.143 → 14.075 | 16.844 → 14.742 |
| 10,000 | hidden | 10,000 | 14.253 → 12.411 | 19.878 → 17.289 | 13.0% | 27.982 → 27.141 | 32.623 → 32.028 |

### Fresh checks above 10% (timings in microseconds)

- hidden-1000-1000 · p95_us rose from 4,716.645 to 5,414.375 (14.8%).
- hidden-1000-1000 · p99_us rose from 5,468.188 to 6,433.938 (17.7%).
- hidden-10000-8 · p99_us rose from 9,567.396 to 10,839.541 (13.3%).

The final build was faster in five of eight pairs on each flagged metric. The checker compares the two builds’ separate medians, which exceeded the limit despite those pair counts. With 41 samples per run, p99 is the single slowest capture. The 10,000-actor p99 also exceeded the previous optimized run by 10.02%. The 10,000 visible actors with shared poses had lower median capture time in all eight pairs.

### Earlier 12-pair checks above 10% (timings in microseconds)

- hidden-100-8 · p99_us rose from 1,645.125 to 1,845.271 (12.2%).
- visible-100-8 · p95_us rose from 1,502.729 to 1,881.875 (25.2%).
- visible-100-8 · p99_us rose from 1,581.833 to 2,368.021 (49.7%).
- hidden-10000-8 · p95_us rose from 3,602.521 to 4,451.021 (23.6%).
- hidden-10000-8 · pack_us rose from 1,112.125 to 1,238.417 (11.4%).

### Primitive state changes

The new `--primitives` mode submits 4,096 boxes or alternating boxes and spheres. Each material and transform retains its own uniform and draw. The control used the same capture cache. Only the reuse of GPU bindings differed. The tests measured color, object ID and wireframe. The shared helper also serves shadow draws, which these scenes did not measure. All six checksums matched across 12 alternating pairs. Negative savings indicate slower captures.

| Pass | Geometry | Before p50 (ms) | After p50 (ms) | Saved | Before p95 (ms) | After p95 (ms) |
|---|---|---:|---:|---:|---:|---:|
| Color | boxes | 6.123 | 4.285 | 30.0% | 8.593 | 6.414 |
| ObjectId | boxes | 4.798 | 4.419 | 7.9% | 7.194 | 5.780 |
| Wireframe | boxes | 5.945 | 4.589 | 22.8% | 8.838 | 6.404 |
| Color | mixed | 5.853 | 5.496 | 6.1% | 8.327 | 7.738 |
| ObjectId | mixed | 5.364 | 5.310 | 1.0% | 7.669 | 7.651 |
| Wireframe | mixed | 7.698 | 7.797 | -1.3% | 11.008 | 11.054 |

Use the [profiling instructions](../../tools/perf-lint/README.md) for the JSON Lines runs. For primitive timings, use the same release example with `--primitives`. Each output line contains pass, fixture and checksum in the first field, then actor count, zero poses, median and p95 in microseconds. The raw crowd CSV groups resource reuse, the combined changes and final lookup reuse into three experiments. Each experiment lists runs in execution order. The previous measurements follow for context.

## Visibility and shared pose bounds

[Individual runs](scaling-runs.csv) · [Before](scaling-pre.jsonl) · [After](scaling-post.jsonl) · [Analyzer performance](lint.md) · [Reproduction](../../tools/perf-lint/README.md)

The highest-ranked finding was work before visibility rejection. Previously, a shared pose only entered the cache when drawn. Now an invisible rig stores its exact posed bounds for the rest of the camera pass. Its first visible instance uploads the skin. Detail selection and material preparation follow the visibility and shadow checks. Orthographic detail selection skips averaging translations because only bone stretch affects projected scale.

These changes were measured together. At 10,000 hidden actors sharing eight poses, bounds evaluations fell from 10,000 to eight, with 9,992 cache hits and no skin uploads. Cache storage added three allocation calls at this size. Visible actors at the same scale kept one draw and 22,560,000 triangles. Every scene preserved the visible count, draws, triangles, draw and skin upload bytes and both frame checksums. The previous 128 quality comparisons reproduced exactly.

### Paired captures in milliseconds

Apple M4 Pro, 24 GiB, Rust 1.95.0 release with crowd-profile enabled. Each row reports the median of five per-run statistics, alternating which version ran first. Each run used eight warmups and 41 timed synchronous captures at 720 × 720, alternating two animation ticks. P99 here is the slowest observation in each run. Pack measures CPU time inside pack_rigged. Capture includes readback and allocation instrumentation. Negative savings indicate slower captures.

| Actors | View | Poses | Pack p50 | Capture p50 | Saved | Capture p95 | Capture p99 |
|---:|---|---:|---:|---:|---:|---:|---:|
| 100 | hidden | 8 | 0.351 → 0.049 | 2.038 → 1.859 | 8.8% | 3.879 → 3.576 | 5.691 → 4.779 |
| 100 | visible | 8 | 0.140 → 0.099 | 2.432 → 2.497 | -2.7% | 3.092 → 3.372 | 4.744 → 4.418 |
| 100 | hidden | 100 | 0.349 → 0.237 | 1.971 → 2.149 | -9.0% | 3.091 → 3.698 | 3.560 → 4.411 |
| 500 | hidden | 8 | 1.464 → 0.152 | 3.530 → 2.271 | 35.7% | 5.603 → 3.676 | 7.166 → 3.732 |
| 500 | visible | 8 | 0.721 → 0.352 | 3.268 → 2.738 | 16.2% | 3.982 → 4.054 | 5.208 → 4.786 |
| 500 | hidden | 500 | 1.669 → 1.158 | 3.958 → 3.020 | 23.7% | 6.141 → 5.115 | 9.930 → 5.244 |
| 1,000 | hidden | 8 | 2.893 → 0.274 | 5.601 → 1.999 | 64.3% | 7.938 → 3.750 | 8.908 → 4.724 |
| 1,000 | visible | 8 | 1.371 → 0.671 | 4.562 → 3.522 | 22.8% | 5.572 → 4.451 | 5.885 → 5.045 |
| 1,000 | hidden | 1,000 | 2.854 → 1.952 | 5.982 → 4.294 | 28.2% | 8.577 → 5.380 | 10.100 → 7.184 |
| 5,000 | hidden | 8 | 13.350 → 0.826 | 16.772 → 4.315 | 74.3% | 20.167 → 6.174 | 22.279 → 6.638 |
| 5,000 | visible | 8 | 5.536 → 2.373 | 11.517 → 7.750 | 32.7% | 14.813 → 10.255 | 16.739 → 10.936 |
| 5,000 | hidden | 5,000 | 12.920 → 8.582 | 18.616 → 14.051 | 24.5% | 23.401 → 17.929 | 24.848 → 21.169 |
| 10,000 | hidden | 8 | 23.431 → 1.815 | 27.440 → 6.615 | 75.9% | 34.763 → 9.083 | 41.798 → 9.853 |
| 10,000 | visible | 8 | 11.397 → 5.175 | 20.917 → 14.156 | 32.3% | 25.703 → 16.679 | 27.536 → 17.401 |
| 10,000 | hidden | 10,000 | 24.190 → 15.902 | 32.719 → 24.668 | 24.6% | 39.501 → 29.251 | 42.440 → 33.286 |

### Regression checks

**Six checks exceeded the 10% budget.** With 100 independent hidden actors, p95 rose 19.6% and p99 rose 23.9%. Median readback waits increased for both hidden workloads at 100 and 10,000 actors. The checker returns a failing status for the before/after comparison. Other processes were active during the measurements. CPU packing medians fell in all 15 scenes, but this does not establish the cause of the slower captures. Recheck tail latency on an idle machine before adopting the new timings as release limits.

The fixture is a synthetic four-influence surface. The camera sees either the entire grid or none of it. This isolates visibility cost and does not measure partial occlusion or multi-part dressed characters. A separate mixed-visibility test compares the result against drawing everything. The example includes the optional counting allocator only with crowd-profile. Avoid comparing absolute times directly with earlier uninstrumented tables.

## Screen-size detail for generated rigs

[Five paired runs](rigged-lod.csv) · [128 frame comparisons](rigged-quality.csv) · [Benchmark code](../../crates/render/examples/crowd.rs)

Both modes use GPU instancing. The baseline draws all 18,050 triangles per rig. The optional levels draw 9,024 at 64 rigs and 4,512 at 256 and 1,024 rigs. All scenes stayed at one draw. The 1,024-rig workload fell from 18,483,200 to 4,620,288 triangles.

Apple M4 Pro, 24 GiB, Rust 1.95.0 release. Times are milliseconds per synchronous 720 × 720 capture including readback. Each cell is the median of five run statistics, alternating which mode ran first, with eight warmups and 41 samples per scene. Time saved uses p50. This is the same synthetic four-weight surface as the instancing experiment below. Compare within each table because the runs took place separately.

| Workload | Full p50 | Reduced p50 | Time saved | Full p95 | Reduced p95 |
|---|---:|---:|---:|---:|---:|
| 64 rigs, 64 poses | 1.589 | 1.165 | 26.7% | 1.889 | 1.502 |
| 64 rigs, 8 poses | 1.437 | 1.060 | 26.3% | 1.713 | 1.411 |
| 256 rigs, 256 poses | 2.781 | 1.956 | 29.7% | 3.053 | 2.209 |
| 256 rigs, 8 poses | 2.354 | 1.364 | 42.0% | 2.804 | 1.614 |
| 1024 rigs, 1024 poses | 8.197 | 4.641 | 43.4% | 8.574 | 5.123 |
| 1024 rigs, 8 poses | 6.000 | 2.679 | 55.3% | 6.387 | 3.085 |

### Image differences and costs

Each row compares eight animation ticks at 0° and 35° with two pose counts. The close-up control uses four poses or one shared pose. Other scenes use independent poses or eight shared poses. Maxima are across 32 matched pairs per row. Changed pixels compare RGBA. Mean absolute RGB error averages over the whole frame, including background, on a 0–255 scale.

| Rigs | Most changed pixels out of 518,400 | Worst mean RGB error | Largest single channel change |
|---|---:|---:|---:|
| 4 | 0 | 0 | 0 |
| 64 | 80 | 0.0042 | 92 |
| 256 | 448 | 0.0255 | 118 |
| 1,024 | 352 | 0.0298 | 118 |

The 96 distant pairs averaged 0.0181% changed pixels. Local differences can be conspicuous. The test uses a nearly planar grid, uniform normals and small lateral bone translations. It does not establish quality on faces, clothing, twisting joints, moving cameras or transitions between levels. The 2,256-triangle level was baked but never selected here.

Bake once with `devtools::models3d_lod::rigged_lods` and install with `Renderer3d::set_rigged_lods` at load time. Full detail remains the default. The median bake took 40.01 ms outside capture. The three alternate lists share one vertex buffer and add 94,752 bytes of GPU indices and 189,504 bytes of CPU index data per registered mesh. Clear with an empty list to release the registration. Open edges remain locked and collapses require identical joint and weight tuples. Assets with continuously varying weights may see no reduction.

Run the following from the workspace root.

```sh
cargo build --release -p render --features d3 --example crowd
target/release/examples/crowd
target/release/examples/crowd --lod
target/release/examples/crowd --quality
```

## GPU instancing

[Raw runs](instancing.csv) · [Research and next experiments](research.md) · [Linter review](lint.md)

Apple M4 Pro, 24 GiB, Rust 1.95.0 release. Times below are milliseconds. Each statistic is the median of the corresponding per-run statistics. The comparison uses the same executable with separate draws (`off`) and instancing (`on`). Five runs per mode alternated which mode went first. Each scene discarded eight warmups and measured 41 synchronous 720 × 720 captures including readback.


| Workload | Before p50 | After p50 | Time saved | Before p95 | After p95 |
|---|---:|---:|---:|---:|---:|
| 64 rigs, 64 poses | 1.693 | 1.564 | 7.6% | 1.958 | 1.729 |
| 64 rigs, 8 poses | 1.602 | 1.453 | 9.3% | 1.759 | 1.617 |
| 256 rigs, 256 poses | 3.173 | 2.659 | 16.2% | 3.352 | 2.844 |
| 256 rigs, 8 poses | 2.781 | 2.166 | 22.1% | 2.976 | 2.271 |
| 1024 rigs, 1024 poses | 10.275 | 7.924 | 22.9% | 10.552 | 8.258 |
| 1024 rigs, 8 poses | 8.164 | 5.912 | 27.6% | 8.630 | 6.125 |

All 12 image checksums matched the original baseline in every run. The 1,024-rig scene went from 1,024 opaque draws to one with 18,483,200 triangles in either mode. The renderer reuses the existing transform and palette uploads. Each instance has its own transform, normal matrix and bone index. The table excludes shader compilation at first use. Smaller scenes were sensitive to background load, particularly the second separate-draw run. The raw file retains every run.

Only adjacent, consecutive opaque draws with matching part, material, LOD and culling can batch. A material change, active morph buffer, subsurface shading or gap breaks the run. Transparency, depth surveys, shadows and diagnostic passes keep their original commands. Devices without sufficient vertex storage support or binding capacity also use separate draws. Real multi-part assets may batch less than this one-part fixture.

## CPU work before rendering

The [CPU fixture](../../crates/skel3d/examples/crowd_cpu.rs) uses 256 actors with distinct finalized poses, 64 bones in four branches and nonidentity inverse binds. Skeleton draw records all actors into a fresh list. Collider rows consume every world collider separately from drawing. They exclude clip sampling and simulation. For each comparison, three runs per build alternate order, with eight warmups and 51 samples per run. The `before` and `after` builds isolate the skeleton changes.


| Workload | Before p50 | After p50 | Time saved | Before p95 | After p95 |
|---|---:|---:|---:|---:|---:|
| Skeleton draw | 1.058 | 1.035 | 2.2% | 1.222 | 1.133 |
| 1 collider per rig | 0.468 | 0.249 | 46.9% | 0.497 | 0.260 |
| 8 colliders per rig | 2.900 | 1.055 | 63.6% | 3.072 | 1.134 |
| 32 colliders per rig | 9.076 | 1.680 | 81.5% | 9.645 | 1.803 |

The draw median moved only slightly. The new path writes matrices directly to the draw list and borrows pose overrides without morph edits. Dense collider requests compose a parent-first prefix once. Sparse queries walk only the requested chain. Both avoid separate quaternion accumulation when only the affine transform is needed.

## Rust profile-guided optimization experiment

These are independent runs of the updated code with explicit host target, comparing `default` and `profiled`. Training used this same fixture. This is an in-sample result and is excluded from the default build. Compare within each table only. Separate runs experienced different system load.


| Workload | Before p50 | After p50 | Time saved | Before p95 | After p95 |
|---|---:|---:|---:|---:|---:|
| Skeleton draw | 0.910 | 0.827 | 9.1% | 1.138 | 0.868 |
| 1 collider per rig | 0.211 | 0.183 | 13.2% | 0.230 | 0.190 |
| 8 colliders per rig | 0.903 | 0.735 | 18.7% | 0.979 | 0.757 |
| 32 colliders per rig | 1.516 | 1.332 | 12.2% | 1.560 | 1.365 |

### Repeat the measurements

```sh
cargo build --release -p render --features d3 --example crowd
target/release/examples/crowd --separate
target/release/examples/crowd
cargo run --release -p skel3d --example crowd_cpu
cargo test --release -p render --features d3 --example crowd
```

The renderer prints draw counts, triangle counts and checksums to stderr. [Reproduce the PGO test](research.md#reproducing-the-compiler-experiment).

## Earlier baseline and pose sharing

Apple M4 Pro, 24 GiB, arm64 macOS, Rust 1.95.0, release build. The baseline is `9c64b6f4e` with the same benchmark added. The candidate shares palettes, reuses visible skin uniforms and simplifies interpolation. [Raw measurements](crowd.csv) include all six runs in order by version. Run order was base, final, final, base, base, final.

### Measurements

Times are milliseconds, lower is better. Each cell is the median of three run statistics. The change column measures the reduction in median time. Small changes can be noise on a shared machine.

| Stage | Rigs | Poses | Baseline p50 | Candidate p50 | Reduction | Baseline p95 | Candidate p95 |
|---|---:|---:|---:|---:|---:|---:|---:|
| capture | 64 | 64 | 1.702 | 1.644 | 3.4% | 1.990 | 1.829 |
| capture | 64 | 8 | 1.674 | 1.527 | 8.8% | 1.874 | 1.769 |
| capture | 256 | 256 | 3.298 | 3.104 | 5.9% | 3.666 | 3.433 |
| capture | 256 | 8 | 3.271 | 2.729 | 16.6% | 3.453 | 3.032 |
| capture | 1024 | 1024 | 10.817 | 9.977 | 7.8% | 11.244 | 10.313 |
| capture | 1024 | 8 | 10.792 | 8.145 | 24.5% | 11.168 | 8.407 |
| prepare | 64 | 64 | 0.055 | 0.023 | 58.9% | 0.066 | 0.029 |
| prepare | 64 | 8 | 0.053 | 0.007 | 87.4% | 0.056 | 0.007 |
| prepare | 256 | 256 | 0.215 | 0.088 | 58.8% | 0.236 | 0.095 |
| prepare | 256 | 8 | 0.213 | 0.021 | 90.3% | 0.230 | 0.021 |
| prepare | 1024 | 1024 | 0.903 | 0.375 | 58.5% | 0.976 | 0.405 |
| prepare | 1024 | 8 | 0.862 | 0.075 | 91.3% | 0.939 | 0.081 |
| prepare | 4096 | 4096 | 3.640 | 1.492 | 59.0% | 3.803 | 1.608 |
| prepare | 4096 | 8 | 3.481 | 0.305 | 91.2% | 3.721 | 0.322 |
| bounds | 64 | 64 | 0.054 | 0.053 | 1.4% | 0.059 | 0.058 |
| bounds | 256 | 256 | 0.211 | 0.211 | -0.4% | 0.229 | 0.220 |
| bounds | 1024 | 1024 | 0.869 | 0.852 | 2.0% | 0.937 | 0.888 |
| bounds | 4096 | 4096 | 3.433 | 3.414 | 0.6% | 3.567 | 3.509 |

### What the numbers cover

Each instance draws a synthetic indexed surface with 9,216 vertices, 18,050 triangles, 64 bones and four influences per vertex. All instances use the same geometry. One case has distinct pose slices for every rig. The other cycles through eight slices. Both alternate between two deformation states. All 12 output image checksums agreed across versions and the two states differed in every scene.

- **capture** measures synchronous offscreen rendering at 720 × 720 including frame construction, submission, waiting and CPU readback. The largest scene submits 18,483,200 triangles. These times do not predict display FPS.
- **prepare** builds and drops the CPU frame halfway between two ticks, including draw matching, interpolation and palettes. Inputs are constructed outside the timer.
- **bounds** measures just the CPU boxes for independent poses. This is a control. The alternative that accumulated extrema before reconstructing the box was slower and was discarded.

The stages use separate runs within each process and overlap in scope. Do not add them. This isolates skinning throughput. It omits animation graph evaluation, gameplay, complex materials, shadows and realistic overdraw. There is no cross-engine comparison.

### Reproduce and extend

For the original comparison, use the revisions before GPU instancing, or disable instancing on the current build. Run these commands with the same [benchmark source](../../crates/render/examples/crowd.rs).

```sh
cargo build --release -p render --features d3 --example crowd
target/release/examples/crowd > run.csv 2> checksums.txt
```

Use `--cpu` for preparation and bounds only. Each configuration discards eight warmups and takes 101 CPU samples or 41 capture samples. The p95 uses nearest rank. Repeat three times per version on the same machine, alternate versions and compare checksums before interpreting timings. Record new version labels and run IDs in the CSV, keeping previous rows. Track tail latency as well as medians.

### Using pose sharing

Allocate a skin pose once with `DrawList3d::alloc_skin_pose` and reuse the returned slice across compatible draws. Separate allocations containing identical values remain distinct. The renderer keys interpolation on both ticks and keeps snapped draws separate from interpolated ones. Unmorphed draws sharing the same model, submesh and palette can reuse the first visible draw's local bounds and GPU uniform. Each still has its own transform, visibility, material and draw command.

At 1,024 visible single-part rigs with eight shared poses, the calculated skin uniform payload falls from 3 MiB to 24 KiB per view (3,072 bytes per uniform). Active morphs bypass that uniform cache. For independent rigs, the next measurements should isolate GPU vertex cost and draw submission with readback disabled, then vary real character meshes, material counts and shadow passes.

The measured comparison preceded a follow-up that skips allocation on morph cache hits and accepts zero-padded inactive morphs. The benchmark uses rigged surfaces without morph targets, so it assigns no performance gain to those edits. A final verification run matched all baseline checksums. The [static review](lint.md) covers the wider engine.

## Terrain material bindings

Run `cargo run --release -p render --features crowd-profile --example terrain_bindings` for each revision and alternate order across eight pairs. The [raw measurements](terrain-runs.csv) use 256 chunks, eight warmups and 61 measured captures per run. Geometry and pipeline state are tracked separately. All three scenarios preserved hashes, draws and triangles. Median capture time fell 8.4% for 16 parts per chunk with uniform culling and 18.0% when culling alternated. The single-part control improved 23.3%. Other system load varied, so the binding counts are the stronger evidence.
