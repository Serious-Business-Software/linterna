# Performance lint review

## Shared bounds follow-up

The [shared bounds comparison](summary.html#shared-bounds) reduced the fraction of hidden actors entering skin preparation from 100% to 0.08% in the 10,000-actor scene. The runtime profile still reports the first eight preparations. Static analysis sees the earlier visibility check and no longer flags this loop. The new scan returned 13,356 leads across 3,693 files with zero unlinked shaders.

## Long tail follow-up

The preceding scan covered 3,693 files with no unlinked shaders. It returned 13,357 leads, including 1,364 in render, render_core and skel3d source. Reproduce with `tools/perf-lint/target/release/perf-lint --profile=docs/performance/crowd-scan.jsonl --jsonl > target/perf-findings.jsonl`. The budget checker now rejects comparisons between different sample and warmup counts. Legacy rows default to 41 samples and eight warmups.

- Late culling scored 20. Distant independent rigs now skip preparation. Shared hidden actors still perform 10,000 lookups, with eight exact pose evaluations and 9,992 hits. Median packing fell 16.3% in that [long comparison](summary.html#tail).
- GPU readback scored 16. Combining the last camera and tone mapping removes a submission. Waiting for the requested image still takes 1.387 ms at the visible median. A separate asynchronous throughput benchmark would measure a different workload.
- Five batch warnings scored 15. Compatible consecutive diagnostic primitives now instance. The scanner still sees fallback draws. Color primitives, terrain and ordered transparent rendering remain candidates. Preserve depth, material and ordering semantics before batching.
- The visible fixture still submits 8.70 triangles per pixel. Any further LOD reduction needs image-quality checks.

## Follow-up after capture and binding changes

The previous run returned **13,346 leads** including **1,355** in the three graphics and animation source trees. The [new benchmark results](crowd.md#capture-and-crowd-follow-up) use a fresh control for each experiment.

- The rigged path now skips repeated GPU cache lookups on consecutive equal rigs and shares orthographic stretch across matching poses. Exact animated bounds must still be available before rejecting a draw.
- The synchronous readback still waits for the requested frame. Retaining one capture target avoids reallocating texture and staging resources.
- The primitive color, diagnostic and shadow paths reuse pipeline and geometry bindings within runs. The checker still flags single-instance calls because they change per-draw uniforms. Terrain and transparent draws need separate workloads before changing ordering or batching.

To reproduce that earlier scan, run `tools/perf-lint/target/release/perf-lint --profile=docs/performance/final-current.jsonl --jsonl > target/perf-findings.jsonl`.

## Previous scanner benchmark and review

The [analyzer](../../tools/perf-lint/README.md) scanned **3,640 Rust files and 52 WGSL files** in crates and xtask. All shader fragments resolved. It returned 13,353 candidates. Tests, examples and tooling are included. **1,366** are in the source trees of render, render_core and skel3d. Findings are leads for investigation and can overlap.

[Benchmark chart](crowd.md) · [Research](research.md) · [Scanner runs](lint-timing.csv)

## Analyzer performance

Both release executables scanned the same working tree five times, alternating order. Timing includes process startup, file reads, analysis, sorting and JSON Lines output redirected to the null device. No runtime profile was supplied. The new version parses files in parallel and merges results in sorted path order. This trades more concurrent CPU and memory use for shorter wall time.

| Scanner | Median wall time | Candidates | Scope |
|---|---:|---:|---|
| Original | 2.1142 s | 11,598 | Rust |
| Extended | 0.5780 s | 13,353 | Rust and WGSL |

Median wall time decreased **72.7%**. The additional 1,755 leads comprise 60 engine pattern matches, 1,334 cross-file witnesses and 361 shader findings. Counts measure coverage, not accuracy. There is no labeled recall or precision estimate.

## Ranked review after profiling

| Score | Finding | Disposition |
|---:|---|---|
| 20 | [Late culling](../../crates/render/src/d3/rigged.rs#L178) | Shared bounds now survive invisible instances within a pass. Moved LOD and material work after rejection. The remaining first evaluation is needed for the exact box. Any earlier rejection must conservatively bound animated motion and shadows. |
| 16 | [GPU readback wait](../../crates/render/src/readback.rs#L63) | Synchronous capture must return pixels. The profile exposed four wait regressions. Benchmark asynchronous throughput separately without removing the synchronization from these comparisons. |
| 15 | [Diagnostic draws](../../crates/render/src/d3/aov.rs#L577), [lighting](../../crates/render/src/d3/lighting.rs#L515), [shadows](../../crates/render/src/d3/lamps.rs#L428) and [terrain](../../crates/render/src/d3/mod.rs#L244) | Seven single-instance sites include three diagnostic paths and a transparent primitive path. The measured crowd already uses one opaque draw. Preserve transparent order and test these sites with their own workloads. |

## Findings and disposition

| Site | What changed or what to measure next |
|---|---|
| [Detail selection](../../crates/render/src/d3/models.rs) | Removed the per-part allocation of a vector of bone references. The [crowd results](crowd.md) measure geometry reduction with this change present in both modes. |
| [Skinned draws](../../crates/render/src/d3/crowd.rs) | Instanced compatible visible opaque jobs in the main pass. The 1,024-rig fixture went from 1,024 draws to one. Measure real multi-part models and shadow passes next. |
| [Skeleton draw](../../crates/skel3d/src/instance.rs) | Direct draw-list storage eliminates both temporary matrix vectors. Finalized overrides without morph edits can be borrowed. The small median change warrants testing heavier animation workloads. |
| [Collider transforms](../../crates/skel3d/src/collide.rs#L191) | Dense requests reuse a parent-first prefix. Sparse requests skip redundant quaternion work. The cutoff of one collider per eight bones is a heuristic based on the fixture. Check wide, shallow rigs and memory pressure before tuning it further. |
| [Reduced-resolution pass](../../crates/render/src/d3/detail.rs) | Cached per-camera bindings for stable viewport pairs and invalidated them on texture resize. Capture tests cover detail levels. No isolated timing claim. |
| [Material lookup](../../crates/render/src/d3/upload.rs) | Merged the validated ascending subsurface list with materials in linear time. This affects loading. No isolated timing claim. |
| [Target lookup](../../crates/render/src/compose.rs#L613) | Left unchanged. The [resolver](../../crates/render_core/src/plan/mod.rs#L416) emits a target immediately before its post chain. Reverse lookup normally succeeds on the first comparison and the plan caps targets at eight. |
| [Arena projectiles](../../crates/samples/src/arena_3d.rs#L811) | Left unchanged. The sample caps live projectiles at six. Investigate batched queries in a larger physics workload before changing hit order. |

## Current candidate distribution

| Area | Whole workspace | Renderer and 3D skeleton source |
|---|---:|---:|
| Rust patterns | 11,658 | 838 |
| Cross-file traversal | 1,334 | 167 |
| WGSL | 361 | 361 |
| **Total** | **13,353** | **1,366** |

Recreate the complete ranked file at target/perf-findings.jsonl using the [run instructions](../../tools/perf-lint/README.md). The profile bonus correlates workload counters with a rule and subsystem. It does not attribute milliseconds to a line of code.
