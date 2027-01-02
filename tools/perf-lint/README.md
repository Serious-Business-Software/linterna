# Linterna performance lint

Run from the repository root. Static analysis uses syn and Naga in parallel. It needs neither a GPU nor an engine build. Rebuild the checker after changing shared WGSL fragments because its template linker embeds dependencies. Paths default to crates and xtask, including tests, examples and inactive Rust feature branches. Findings are advisory. Unreadable files, Rust parse failures, unresolved WGSL and failed baseline checks cause a nonzero exit.

```sh
cargo build --release --locked --manifest-path tools/perf-lint/Cargo.toml
lint=tools/perf-lint/target/release/perf-lint
"$lint" --min=13 crates/render/src
"$lint" --rule=cross-function-n+1 crates/render/src crates/render_core/src
"$lint" --rule=shader-skin crates/render/src/d3
mkdir -p target
"$lint" --profile=docs/performance/scaling-post.jsonl --jsonl > target/perf-findings.jsonl
cargo test --locked --manifest-path tools/perf-lint/Cargo.toml
```

[Reviewed findings](../../docs/performance/lint.md) · [Benchmark chart](../../docs/performance/crowd.md)

## Rule catalog

| Area | Values for --rule |
|---|---|
| Memory | large-local, quadratic-storage, row-allocations, bucket-growth, exact-growth, shrink-loop |
| Storage | whole-file, large-embed, embedded-copy |
| Repeated traversal | indexed-scan, rotate-loop, rescan, query, nested, shift, sort, cross-function-n+1 |
| Frame data | allocate, capacity, copy, pose, math, large-value-copy, temporary-collection, cache-thrashing, missing-dirty-check |
| Animation | redundant-skinning, duplicate-palette, hierarchy-rewalk, multipass-duplication |
| Rendering | late-culling, missing-lod, batch-break, gpu-roundtrip, oversized-upload |
| GPU commands | gpu-compile, gpu-resource, gpu-transfer, gpu-sync, gpu-state, draw |
| CPU execution | invariant-work, data-locality, unnecessary-precision, simd-opportunity, parallel-overhead, false-sharing |
| Scheduling and I/O | sync, nested-tasks, io, log, codec |
| WGSL | shader-inverse, shader-math, shader-fragment, shader-uniform, shader-branch, shader-index, shader-sample, shader-vertex, shader-skin, shader-layout, shader-depth |

### Memory review

Run from the repository root. A literal local array triggers at a lower bound of 16 KiB. Embedded files use on-disk lengths of at least 64 KiB for literal paths inside the checkout. Check the linked binary before counting embedded bytes, since feature selection, stripping and deduplication affect what ships. Whole-file reads are review leads even during loading because encoded and decoded copies can overlap. Filter by score to prioritize loops and frame functions.

The checker recognizes repeated dimensions in storage expressions, nested populated vector rows, repeated exact reservations, shrinking during a frame, advancing freshly constructed iterators by variable offsets and rotating likely slices. It has no type information or general macro expansion. A bounded square or deliberate scratch allocation can be the right trade-off. Verify the high-water mark and runtime on a representative workload.

## Runtime profiling and regression checks

The crowd-profile feature adds timing and renderer counters. The standalone tool below also counts allocations. The regular example omits that metric and uses the application allocator. Build once, compare repeated runs on the same machine with the same build settings and keep both the original and candidate data. Run without competing workloads when possible. Profiling changes timing. The ordinary renderer builds without these counters.

```sh
cargo build --release --manifest-path tools/crowd-profile/Cargo.toml
for n in 1 2 3 4 5; do
  tools/crowd-profile/target/release/crowd-profile --profile > "target/crowd-$n.jsonl"
done
python3 tools/perf-lint/median.py target/crowd-[1-5].jsonl > target/crowd.jsonl
"$lint" --profile=target/crowd.jsonl --baseline=docs/performance/scaling-post.jsonl --profile-only
tools/crowd-profile/target/release/crowd-profile --quality > target/quality.csv
"$lint" --profile=target/quality.csv --baseline=docs/performance/rigged-quality.csv --profile-only
```

Without --profile-only the scanner also ranks matching source rules. The JSON Lines file has one object per unique scene. See [sample rows](../../docs/performance/scaling-post.jsonl). The median helper requires identical scene sets and deterministic fields. The checker also accepts the exact numeric CSV header emitted by --quality. Quality rows compare each matched camera, tick, pose count and grid width. A missing baseline scene, changed scene identity, changed image checksum or increased deterministic cost fails the comparison. Capture p50/p95/p99, packing and readback medians, and allocations allow 10% growth. A 25% increase in packing time per actor between consecutive sizes or a p99 above 1.5 times the median triggers an advisory. Investigate failures before accepting a new baseline.

The benchmark alternates two poses in time. Capture includes readback. The two image checksums sample the first two warmups. Counters reflect the last frame except for median CPU packing time, CPU blocking on readback, and process-wide allocation plus reallocation calls. Other counters cover pose-bound evaluations, remapped bone slots, pose cache hits and misses, generated mesh evictions, draw and skin upload payloads, and the number of actors rejected after pose lookup. The changed actor denominator assumes every actor animates. Triangles per pixel uses the full viewport. Batch reasons count adjacent opaque job boundaries by their first blocker, including fallback, subsurface, morph, draw gap, part, LOD or material. They cannot count every possible reorder.

## Interpreting results

Each entry gives a location, function, operation, excerpt, suggestion and nearest repetition line. A missing repetition line can indicate a hot function or shader. Rust scores weight operation cost, loop context, frame-sensitive names and source paths. The graph reports one shortest witness per repeated caller and target, up to five call edges, with the root file and repetition line in the operation. A name must have one definition in the scanned set. Narrowing the files can change resolution. Common standard-library names are excluded. Method dispatch, aliases, conditions, macro expansions and actual trip counts remain uncertain.

Runtime warnings add four or six points to matching rules within the generated rig, skin, crowd or readback paths. JSON includes profile_bonus. These are workload-level correlations. A high score does not prove that one line consumed the measured time. Readback waits are intentional in synchronous captures.

Engine rules use loop order, identifiers and expression structure. They cannot prove dominance, mutation, actual type sizes, memory locality, thread contention or numerical tolerance. A cache guard can be inside a helper. Verify with measurements and preserve fixed-point determinism, blend order and conservative bounds.

Shader analysis inspects parsed WGSL expressions and control flow. The linker appends engine dependencies to keep locations local. Runtime-generated variants and inline Rust strings are outside the scan. Repeated syntax may execute on mutually exclusive paths. Varying branches may be coherent and drivers may fold redundant expressions. Compare image error and GPU measurements before changing shaders.

### Long tail checks

Use the same release example with `--tail` in place of `--profile` on both revisions. This runs the visible 1,000-actor control and two hidden crowds (1,000 independent poses and 10,000 actors sharing eight poses). Redirect stdout to JSONL and stderr to a separate CSV per run. The headerless CSV columns are actors, poses, sample index, capture µs, packing µs, readback wait µs and allocation count. Each scene warms up for 24 frames before measuring 401 frames. Alternate executable order across pairs and aggregate each revision separately with median.py. Compare like sample counts. The 401-frame p99 is the fifth slowest observation, while the 41-frame p99 is the maximum.

## Track workspace coverage

Build the release linter above and run `python3 tools/perf-lint/coverage.py` from the repository root. This scans working copies of Git-indexed paths, including the analyzer, platform glue, tests and examples. Stage new files before running. It refreshes the coverage table in docs/performance/summary.html and coverage.csv. Other benchmark panels are preserved.

- `target/perf-coverage/files.csv` inventories every indexed file, including zero-hit and unsupported paths.
- `interfaces.csv` indexes declarations by source and line with candidate counts for Rust routine spans. It includes private routines, foreign declarations, trait defaults and required methods. A span can include nested functions. Visibility is syntactic and does not resolve exports.
- `inventory.jsonl` is the per-file output of `--inventory=FILE`. `findings.jsonl` holds unweighted Rust and WGSL leads. No macro expansion, generated artifacts or dynamic call tracing is performed.
- `platform.csv` contains lexical review prompts for web, mobile, support scripts and templates. Patterns can match comments, skip multiline constructs or miss language-specific declarations. No Rust scores are applied to those prompts.

Benchmark hints are filename matches only. Check actual runtime coverage independently. A file with zero findings can still be expensive.

### Sorting and selection

- `sort-truncate` matches adjacent sort and truncate statements on the same path or field. Compare input size N to the retained count K. For small K consider a bounded heap or partial selection followed by sorting the prefix. Include the original position as a final comparison key if stable ties affect the cutoff.
- `comparison-work` inspects inline sort callbacks for repeated searches, reductions and conversions. Compare cached keys or a lookup table against the original and measure extra memory. Already cached keys are excluded.

Both checks are syntactic. They cannot infer collection size, prove purity or see costs hidden in named functions.

### Physics scaling

| Rule | Trigger | Verify |
|---|---|---|
| `collider-rescan` | Nested full traversals of the same collider table | Measure separated bodies with and without tile maps. Check the broad phase before adding an index. |
| `collider-owner-scan` | Loop rejects other owners with an early continue | Check the caller count. One scan per mover can turn into quadratic work. |
| `spatial-rebuild` | New broad phase or spatial index inside solve or query helpers | Check dirty bounds, movement, restore and command invalidation. |
| `solver-state-copy` | Tick functions cloning whole body, topology or warm-start fields | Keep rollback atomic and compare snapshot bytes after rejected steps. |
| `prediction-cap` | Prediction or cache function clamps against a named horizon, TTL or interval | Compare p99 and worst ticks over multiple refreshes. Check whether a conservative crossing time could replace the cap. |

These are syntax checks. They do not follow aliases or prove that a caller guard, like the no-tile check in the position pass, excludes a workload. Combine them with cross-function findings and the release fixtures under `tools/physics-compare`.

### Dynamic 2D physics

Look for these rules in JSONL output. They identify syntax worth profiling.
The scanner cannot prove that a fallback runs frequently or that a compiler
failed to hoist an expression.

- `fixed-solver-passes` checks iteration ranges calling manifold or joint solvers without visible convergence handling.
- `shape-projections` checks chained edge axes projected in a loop. Verify orientation and tied faces against general clipping.
- `owner-retain` and `owner-filter` flag collider or joint traversals by body. Vary removal counts independently of world size.
- `body-reconcile` finds body entry lookups during topology-wide traversal. Test replacement of an existing identifier.
- `uniform-gravity` checks configuration gravity scaled by dt in body loops.
- `contact-mass` identifies effective mass calculations in manifold solve routines. Check cache lifetime across pose changes and measure scratch space.

### Active contacts

The active contact rules identify work to measure on a moving scene. Compare
a coupled stack with independent movers sharing a fixed support. A guarded
general solver still appears in the report.

- `contact-island-build` flags island construction from contact or manifold lists during a solve or step.
- `warm-point-lookup` flags repeated contact impulse tree lookups in loops and manifold builders.
- `contact-edge-sets` flags materialized touching pairs in step and contact routines.
- `warm-map-rebuild` finds collection into the contact impulse map. Measure before changing it. Per-face slot counts can change while total length stays fixed.

For a candidate shortcut, compare full snapshots, solver counters, and event
edges for each tick. Exercise friction, extra candidates and contact loss.

### Constrained targets

The normal Rust scan includes eight platform checks. Run coverage.py with
Python 3.11+ after a release build to also write target/perf-coverage/manifests.csv.

- wide-math and frame-float flag explicit wide casts, typed literals or conversions in arithmetic on small target paths. Inferred types and optimizations are invisible.
- frame-heap looks for formatting, collection and owned storage in frame code. Error messages are often cold. Check allocations before changing them.
- stack-array estimates local primitive arrays of at least 2 KiB. Confirm actual stack usage with high-water measurements.
- mono-size flags generic functions spanning at least 60 lines. Inspect release symbols for duplication before sharing code.
- wasm-growth and js-boundary flag explicit growth and likely browser host calls. Also check the benchmark's linear memory growth for implicit allocation effects.
- span-edge-mask flags repeated clipping of interior words in one-bit rendering.

The manifest pass flags direct dependencies without a matching Rust token,
default features pulling in multiple optional dependencies, and apparently
external-only features. It follows local feature aliases and strong dependency
features. It cannot resolve build scripts, generated code, cfg combinations,
external users or macros. Check the target-specific Cargo tree and linked size.

### Drop Line buffer checks

- `stroke-buffer` flags inline `vec!`, `collect()` and `to_vec()` arguments to line, stroke and polyline calls in small-target code. Pass an iterator where the draw list can reuse storage.
- `event-buffer-reset` looks for a session tick replacing its event list from a fresh context. Keep recorded events intact when recycling unrecorded storage.
- `discarded-strokes` looks for draw-list clearing that also empties the spare line pool. Bound retained capacity and benchmark objects leaving and reentering view.

These are syntax checks. They can miss aliases or renamed helpers and cannot prove a heap allocation. Inline test findings score six points lower and frame-heap findings in method arguments to `log` score five lower. Check the warmed title and fishing probes for measured allocation counts.
