# L3D2 Cooked 3D Asset Format Design

**Date:** 2026-12-26  
**Branch / Worktree:** `feat/l3d2-format` (`.worktrees/l3d2-format`, branched from `develop` at `dac39deeb`)  
**Status:** Ready for owner approval (builder check complete; all five review questions resolved)  
**Scope:** Linterna (`crates/assets3d`, `crates/devtools`, `crates/render`, `crates/skel3d`, `crates/scene3d`, `crates/build_*`, `xtask`)

---

## 1. Intent and Why

Linterna games target limited-resource hardware—low-end mobile phones (iOS/Android), WebGL2/WASM browsers with tight download and memory ceilings, integrated GPUs, and headless CI/agent runners.

Today, Linterna's `L3D1` format (`crates/assets3d/src/l3d.rs`) already beats runtime `.glb` loading by pre-converting simulation data to fixed-point and interleaving vertices. However, inspecting the current `L3D1` pipeline reveals six structural bottlenecks that waste bandwidth, RAM, VRAM, and CPU on constrained systems:

1. **Uncompressed RGBA8 textures + runtime CPU mipmaps:** `L3D1` embeds raw RGBA8 pixel arrays with no mipmaps (16 MiB per 2K texture inside the binary/WASM bundle), and `Renderer3d::upload_mipped` (`crates/render/src/d3/models.rs`) computes every mip level on the CPU (including `powf` sRGB/linear conversions and normal renormalization) on first draw.
2. **Whole-file SHA-256 + sequential copy-decode:** `verify_l3d_body` (`crates/assets3d/src/l3d_dec.rs`) hashes the entire multi-megabyte `.l3d` payload even during headless `decode_l3d_sim()`, and deserialization allocates intermediate `Vec<L3dVertexWords>` / `Vec<u32>` heap copies before uploading to `wgpu`.
3. **Oversized 72-byte vertices + unoptimized geometry:** Every vertex—even on static props with no skinning, `uv1`, or vertex colors—is 72 bytes (`L3dVertexWords`), indices are always `u32`, duplicate vertices from non-indexed exports are never welded, triangles are not vertex-cache/overdraw ordered, and no LODs exist.
4. **First-draw wireframe `BTreeSet` hitch:** `upload_model` builds a `BTreeSet`-deduplicated wireframe `edge_buffer` for every submesh on first draw, even in production gameplay where wireframe AOV capture is never used.
5. **Dense morph targets + permanent CPU vertex copies:** Morph targets are stored as dense per-vertex `[u32; 3]` arrays, `CachedSubmesh3d` keeps a permanent CPU copy of `base_vertices` even for static/non-morphed meshes, and `blend_morph_vertices` loops over and renormalizes every vertex.
6. **Uncompressed animation tracks:** Keyframe timestamps (`u64`) and rotations (`[i32; 4]`) are stored uncompressed, and bone trees are re-sorted at runtime in `skel3d`.

**Why a two-tier pipeline:** Keep **GLB (glTF 2.0)** as the authoring and interchange format between Blender, Arcilla, and Linterna, and evolve **`.l3d` (`L3D2`)** as Linterna's GPU- and engine-cooked runtime format. One format should never have to satisfy both DCC editing and low-spec GPU execution.

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
- **Shrink bundle/download size by 6×–15×** on textured 3D models via offline mipmaps, channel-minimal / GPU block-compressed textures, compact vertices, sparse morphs, compressed clips, and `miniz_oxide` chunk compression.
- **Shrink VRAM and GPU texture-fetch bandwidth by 4×–8×** on hardware supporting BCn (Desktop) or ETC2/EAC (Mobile), and by **2×** on normal/AO/roughness maps even on uncompressed `Portable` builds.
- **Cut vertex buffer memory and vertex-fetch bandwidth by ~2×** (72 B → 32 B static, 44 B skinned) plus `u16` indices and Forsyth vertex-cache/overdraw reordering.
- **Eliminate first-draw CPU hitches:** zero runtime mipmap generation, zero eager wireframe `edge_buffer` construction, zero whole-file hashing during headless simulation startup, and zero desktop WebGL2 CPU block-decode hitches.
- **Cut CPU RAM duplication:** drop `base_vertices` on submeshes with zero morph targets; decode sparse morphs only over non-zero vertices; allow zero-copy aligned uploads for uncompressed chunks.
- **Preserve cross-platform replay determinism:** packing the same model under different presentation profiles (`Portable`, `DesktopBc`, `MobileEtc2`) MUST produce byte-identical `SIM0` chunks and identical gameplay hashes.
- **Zero broken existing tests or gate overrides:** Every existing immutable test in `crates/devtools/tests/`, `crates/samples/tests/`, `crates/assets3d/tests/`, and `crates/render/tests/` must continue passing unmodified under `cargo xtask gate`.

### Non-Goals
- Replacing `.glb` as the interchange format with Blender or Arcilla.
- Building a direct Arcilla → `.l3d` exporter in `/Users/aaron/code/render` in this work (`.glb` remains the single input to Linterna's cooker).
- Replacing `include_bytes!` static `ModelPack` embedding with runtime file/network asset streaming (though `L3D2`'s chunk directory is designed to be streaming-ready for future work).
- Adding GPU instancing, indirect drawing, or hardware ray tracing to `Renderer3d` (separate renderer milestones).
- Adding new third-party crates outside Linterna's `APPROVED` list (especially C/C++ FFI crates like Basis Universal or meshoptimizer).

### Anti-Goals (Failure Modes Even If It Technically Works)
- **Breaking determinism or cross-platform replays:** A texture compression choice, mip cap, or LOD reduction changing `ModelSimData`, `SkeletonData3d`, hitboxes, or `sim_hash`.
- **Breaking WebGL2 / `llvmpipe` / CI portability:** Requiring GPU features (`TEXTURE_COMPRESSION_BC`/`ETC2`) unconditionally, emitting WGSL built-ins denied by `render::shader::portable_violations`, or failing to render a compressed `.l3d` on a software adapter.
- **Breaking Linterna's static gates:** Introducing `unsafe` code, introducing floats into `FLOAT_FREE_CRATES` (`assets3d`, `skel3d`, `scene3d`, etc.), adding `build.rs` (`custom-build`) or `proc-macro` targets, adding unapproved crates, editing immutable tests, or breaking byte-identical deterministic packing.
- **Silent visual corruption:** Quantizing normals/tangents, UVs, or morphs without verifiable error bounds or breaking mirrored tangent handedness / cutout alpha mip edges.

---

## 3. Hard Constraints (From Existing Engine Gates)

1. **`#![forbid(unsafe_code)]`** across all workspace crates (`xtask/src/gate/checks/static_checks.rs`). Zero-copy slice views must use safe `&[u8]` / `bytemuck` (no pointer casts or `mmap` unsafe blocks).
2. **Float-free simulation crates:** `assets3d` is in `FLOAT_FREE_CRATES`. All float math (vertex welding epsilon checks, normal/tangent Q-tangent packing, Forsyth cache optimization, LOD simplification, mipmap filtering, BCn/ETC2 block encoding) MUST live in host-only `crates/devtools` (cook time) or `crates/render` (GPU upload / fallback block decode), NEVER in `crates/assets3d`.
3. **Zero new external crates:** Use only crates already in `APPROVED` (`miniz_oxide`, `bytemuck`, `sha2`, `png`, `wgpu`, `rayon`, etc.).
4. **No `build.rs` or `proc-macro` targets:** `xtask/src/gate/checks/targets.rs` (`docs/PROCESS.md` §6.1f) permanently forbids adding `custom-build` or `proc-macro` targets.
5. **Immutable existing tests:** Existing `tests/*.rs` files stay untouched; no `--allow-protected-edits` or `--allow-answer-key-failure` gate overrides are assumed or required.
6. **WebGL2 Baseline (`downlevel_webgl2_defaults`):**
   - All WGSL must pass `render::shader::portable_violations` (`<= 8` inter-stage locations, `<= 4` bind groups, uniform buffers only, no `unpack4x8*` / `extractBits` / storage buffers).
   - Vertex attribute unpacking must use core WebGL2 hardware vertex formats (`Float32x3`, `Float32x2`, `Snorm16x4`, `Unorm8x4`, `Uint8x4`, `Unorm16x4`).
   - `DrawUniform3d` stays within `DRAW_STRIDE = 256` bytes (48 bytes of `_pad` are currently free).
   - `MAX_SKIN_BONES = 64` per submesh draw remains unchanged.
7. **Deterministic packing:** Repeated runs of `cargo xtask assets` on identical inputs must emit byte-identical `.l3d` files (sorted maps/sets, fixed seeds/tie-breakers, fixed `miniz_oxide` compression level).
8. **File-size & step-size discipline:** Respect Linterna's 300-line module limit and 300-changed-engine-lines-per-step gate (`docs/PROCESS.md`) by splitting the codec, mesh optimizer, texture encoders, and fallback decoders into focused submodules and gated steps.

---

## 4. Approaches Considered

| Approach | Summary | Trade-offs | Verdict |
|---|---|---|---|
| **1. Portable Single-Blob `L3D2`** | Chunked container, compact vertices, `u16` indices, Forsyth + shared-VB LODs, sparse morphs, compressed clips, pre-mipped `R8`/`RG8`/`RGBA8` + `miniz_oxide`. | Simplest pipeline; one blob works everywhere; zero new crates. Misses **4×–8×** hardware VRAM and texture-fetch bandwidth savings on albedo/normal/AO maps on Desktop and Mobile. | Rejected — leaves the biggest GPU win on limited hardware on the table. |
| **2. Hardware Block-Compressed Multi-Profile `L3D2`** | Everything in Approach 1 **plus** pure-Rust offline BC1/3/4/5 (Desktop) and ETC2/EAC (Mobile) mip encoders in `devtools`, opportunistic `wgpu` feature negotiation, and a pure-Rust software block fallback decoder in `render`. | Maximum win across download size, RAM, VRAM, GPU bandwidth, and load time; zero new crates; safe Rust; every `.l3d` still renders on software/fallback GPUs. Moderate cooker complexity, cleanly phased across gated steps. | **Selected** |
| **3. Approach 2 + Runtime Streaming + Direct Arcilla Export** | Adds on-demand level streaming/eviction replacing `include_bytes!` and a second `.l3d` writer inside `/Users/aaron/code/render`. | Solves multi-level process RAM ceilings eventually, but spans two repos, rewrites every platform bundler, and creates two `.l3d` writers before the format is battle-tested. | Deferred — `L3D2`'s chunk directory keeps streaming easy to layer on later. |

---

## 5. `L3D2` Format Specification

### 5.1 Wire Framing & Chunk Directory

All integers are **little-endian**. `L3D2` starts with a fixed **128-byte header**, followed by a fixed-size **chunk directory** (`chunk_count * 32` bytes), followed by **16-byte-aligned** chunk payloads.

```text
Offset  Size  Field
0       4     magic: [u8; 4] = *b"L3D2"
4       2     version: u16 = 2
6       2     header_flags: u16 (bit 0 = has_debug_edges, bits 1..15 = 0)
8       1     profile_id: u8 (0 = Portable, 1 = DesktopBc, 2 = MobileEtc2)
9       1     chunk_count: u8 (max 16)
10      2     reserved: u16 = 0
12      4     total_byte_len: u32
16      32    sim_fingerprint: [u8; 32]   // SHA-256 of canonical simulation-relevant inputs
48      32    render_fingerprint: [u8; 32]// SHA-256 of full source GLB + pack profile/options
80      32    sim_sha256: [u8; 32]        // SHA-256 of raw SIM0 chunk bytes (or 0 if absent)
112     16    reserved_pad: [u8; 16]      // Zero-filled; header ends at byte 128
```

Followed immediately at offset 128 by `chunk_count` entries of **32 bytes each**:

```text
Offset  Size  Field
0       4     tag: [u8; 4]                // FourCC chunk identifier
4       1     codec: u8                   // 0 = Raw (uncompressed), 1 = Deflate (miniz_oxide), 2 = DeflateRows (`TEXD` only)
5       1     align_log2: u8              // Required payload alignment (default 4 => 16 bytes)
6       2     flags: u16                  // Chunk-specific flags (0 if unused)
8       4     byte_offset: u32            // Offset from start of file, multiple of (1 << align_log2)
12      4     stored_len: u32             // Byte length stored in file
16      4     raw_len: u32                // Uncompressed byte length (== stored_len if Raw)
20      4     crc32: u32                  // IEEE CRC-32 of stored payload bytes (fast integrity check)
24      8     reserved: u64 = 0
```

**Footer:** A 32-byte `full_sha256` trailer at `total_byte_len - 32` over `[0..total_byte_len - 32]` (validated by `xtask` verification, asset tests, and optional full-file integrity verification).

**Inflate safety cap:** Decoders enforce a strict maximum uncompressed chunk cap (`MAX_RAW_CHUNK_BYTES = 64 MiB`, and `raw_len` checked before allocation) to defeat zip-bomb payloads.

**Standard Chunk Tags (in canonical order):**
1. `SIM0` — Always **Raw** (`codec = 0`), placed first. Contains `ModelSimData`, `SkinBindAsset3d` (topologically pre-sorted), `RawClipAsset3d` (compressed tracks + exact events), and per-submesh morph metadata (`morph_count`, `default_morph_weights`). Everything needed by headless simulation (`scene3d`, `physics3d`, `skel3d`) lives here.
2. `META` — Submesh table (vertex format, vertex/index counts, LOD ranges, material index, skin index, bone palette, name, part order, morph target names), material table (`MaterialAsset3d` + channel layout flags), and texture descriptor table (`width`, `height`, `mip_count`, `TexFormat`, `MipKind`, byte offsets into `TEXD`).
3. `VERT` — Concatenated packed vertex streams (16-byte aligned per submesh).
4. `INDX` — Concatenated `u16` / `u32` index buffers (4-byte aligned per submesh, covering all LOD index ranges).
5. `MRPH` — Sparse quantized morph target deltas (omitted when the model has zero morph targets).
6. `TEXD` — Pre-mipped texture payloads (mip `0..mip_count` concatenated per texture, 4-byte aligned per mip level, DEFLATE-compressed via `miniz_oxide` when smaller than raw).
7. `EDGE` *(optional, omitted in release packs)* — Precomputed wireframe edge indices, included only if debug wireframe packing is explicitly requested.

**Cross-profile replay invariance:** `SIM0`, `sim_fingerprint`, and `sim_sha256` depend ONLY on simulation-relevant source data and never on `profile_id`, texture format, `max_texture_size`, vertex layout, or LOD simplification. Two builds with different rendering profiles produce bit-for-bit identical `SIM0` chunks and identical gameplay hashes.

---

### 5.2 Public API & Float-Free Crate Boundary *(Engineer Call)*

Because `crates/assets3d` is in `FLOAT_FREE_CRATES` and existing immutable tests must stay untouched, the API boundary separates unpacked authoring/L3D1 data from cooked `L3D2` views:

1. **Keep `ModelAsset3d` as the unpacked GLB / `L3D1` representation:**
   - `ModelAsset3d::from_glb_bytes*` and `ModelAsset3d::encode_l3d()` (`L3D1`) remain unchanged so every existing `assets3d` and `render/tests/d3_*.rs` test passes verbatim.
   - `ModelAsset3d::decode_l3d(bytes)` inspects `bytes[..4]`:
     - `*b"L3D1"` → existing full `L3D1` decoder.
     - `*b"L3D2"` → decodes the whole pack in integer arithmetic: `fingerprint = sim_fingerprint`, full `sim`, `skins`, `clips` and `materials`, and for each submesh its metadata, `LOD0` vertices and indices, and dense morph deltas. Each texture's largest mip comes back as RGBA8, block-compressed formats included. Normals, tangents, morph deltas and compressed textures are as close to the source as the pack stores them. The engine never calls this for `L3D2`: the renderer uploads from `L3dView`, and the simulation loads `L3dSimBundle`.
   - `ModelAsset3d::decode_l3d_sim(bytes)` keeps its exact signature `Result<([u8; 32], ModelSimData), Asset3dError>`, routing `*b"L3D2"` through `SIM0` + `sim_sha256` only (never hashing or decoding render chunks).
2. **Add `L3dSimBundle` (fast headless simulation load):**
   - `pub struct L3dSimBundle { pub sim_fingerprint: [u8; 32], pub sim: ModelSimData, pub skins: Vec<SkinBindAsset3d>, pub clips: Vec<RawClipAsset3d>, pub morph_count: u16, pub default_morph_weights: Vec<Fx> }`
   - `L3dSimBundle::decode(bytes: &[u8]) -> Result<Self, Asset3dError>` reads only `SIM0` + `sim_sha256` on `L3D2` (and falls back cleanly on `L3D1`).
   - Add `SkeletonData3d::from_sim(&L3dSimBundle) -> Result<Self, Skel3dError>` in `crates/skel3d` and `Scene3d::bind_sim(&[L3dSimBundle])` in `crates/scene3d` so headless games (`samples/src/arena_3d.rs`) load physics, sockets, skeletons, and clips without ever allocating geometry or texture memory.
3. **Add `L3dView<'a>` (float-free zero-copy `L3D2` reader for `Renderer3d`):**
   - Lives in `crates/assets3d` (100% float-free, `#![forbid(unsafe_code)]`).
   - `L3dView::parse(bytes: &'a [u8]) -> Result<Self, Asset3dError>` validates header, chunk directory bounds/alignment, and chunk `crc32`s without unpacking geometry or textures.
   - Exposes `header()`, `meta() -> Result<L3dMeta, Asset3dError>`, and `chunk_bytes(tag) -> Result<Cow<'a, [u8]>, Asset3dError>` (returns `Cow::Borrowed` zero-copy slice when `codec == 0`, or inflates via `miniz_oxide` into `Cow::Owned` when `codec == 1`).
   - `L3dCookedModel` (built in `crates/devtools`, serialized via `encode_l3d2` in `crates/assets3d` using pure integer/byte slices — zero floats in `assets3d`).
4. **Permanent lightweight `L3D1` upload adapter in `Renderer3d`:**
   - `ModelCache3d::ensure` checks `bytes[..4]`:
     - `*b"L3D2"` → parses `L3dView` and uploads directly.
     - `*b"L3D1"` → decodes `ModelAsset3d` and converts `L3dVertexWords` on the fly (~30 lines in `crates/render`) to the unified compact Q-tangent vertex buffer before uploading. That avoids maintaining duplicate render pipelines while keeping all existing `crates/render/tests/d3_*.rs` tests green unmodified.

---

### 5.3 Geometry, Vertex Layouts, & Shared-VB LODs

#### Vertex Formats (WebGL2-Native Hardware Unpacking)

`L3D2` replaces the one-size-fits-all 72-byte `L3dVertexWords` with compact, `#[repr(C)]` `bytemuck::Pod` vertex layouts selected per submesh via `VertexFormatId` (`u8`) in `META`:

| Format | Byte Size | Attributes (`wgpu::VertexFormat`) | When Used |
|---|---:|---|---|
| `Static32` | **32 B** | `@loc(0) pos: Float32x3` (12 B), `@loc(1) qtangent: Snorm16x4` (8 B), `@loc(2) color: Unorm8x4` (4 B), `@loc(3) uv0: Float32x2` (8 B) | Static meshes with 0 or 1 UV set (default; 55% smaller than 72 B) |
| `StaticUv1_40` | **40 B** | `Static32` + `@loc(4) uv1: Float32x2` (8 B) | Static meshes whose material actually uses `tex_coord == 1` |
| `Skinned44` | **44 B** | `Static32` + `@loc(5) joints: Uint8x4` (4 B), `@loc(6) weights: Unorm16x4` (8 B) | Skinned meshes with 0 or 1 UV set (39% smaller than 72 B) |
| `SkinnedUv1_52` | **52 B** | `StaticUv1_40` + `@loc(5) joints: Uint8x4` (4 B), `@loc(6) weights: Unorm16x4` (8 B) | Skinned meshes using `tex_coord == 1` |

*Engineer calls:*
- **Keep `pos` as `Float32x3` and `uv0`/`uv1` as `Float32x2`:** Avoids inter-submesh seam cracking (e.g., across 64-bone splits), preserves arbitrary UV tiling precision on large worlds, and keeps `@location(0)` identical for `shadow.wgsl` and `aov.rs` with zero extra dequantization uniforms.
- **Keep `weights` as `Unorm16x4` (8 B):** Preserves Linterna's existing 16-bit skinning weight accuracy while still cutting skinned vertices from 72 B → 44 B.
- **Q-tangent (`Snorm16x4`, 8 B) for Normal + Tangent + Handedness:** Encodes the full orthonormal `(T, B, N)` tangent frame as a unit quaternion `q` in `devtools`:
  - Reflection (mirrored UV handedness `tangent.w < 0`) is encoded in the sign of `q.w` (`q.w >= +1/32767` for right-handed `+1`, `q.w <= -1/32767` for mirrored `-1`; near-zero `|q.w|` is clamped to `±1/32767` and renormalized before quantizing to `i16`).
  - In WGSL (`pbr_textured.wgsl`, `skin.wgsl`, `aov.rs`), decoding `N`, `T`, and `handedness` from `vec4<f32>` (`Snorm16x4`) uses only basic multiplies/adds and `select` (100% GLSL ES 3.00 / `portable_violations` compliant, no bit-unpack built-ins):
    ```wgsl
    fn decode_qtangent_n(q: vec4<f32>) -> vec3<f32> {
        let qn = normalize(q);
        return vec3<f32>(
            2.0 * (qn.x * qn.z + qn.w * qn.y),
            2.0 * (qn.y * qn.z - qn.w * qn.x),
            1.0 - 2.0 * (qn.x * qn.x + qn.y * qn.y),
        );
    }
    fn decode_qtangent_t(q: vec4<f32>) -> vec4<f32> {
        let qn = normalize(q);
        let t = vec3<f32>(
            1.0 - 2.0 * (qn.y * qn.y + qn.z * qn.z),
            2.0 * (qn.x * qn.y + qn.w * qn.z),
            2.0 * (qn.x * qn.z - qn.w * qn.y),
        );
        return vec4<f32>(t, select(-1.0, 1.0, q.w >= 0.0));
    }
    ```
  - **Accuracy gate:** Cooker tests verify decoded normal and tangent error `< 0.05°` and exact handedness sign preservation on mirrored UV seams.

#### Offline Mesh Optimization (`crates/devtools`)

Run deterministically during `prepare_model_for_pack`:
1. **Exact vertex welding:** Deduplicate identical vertices (exact bit match on quantized vertex fields AND sparse morph deltas for every target, so morph seams never weld incorrectly). Fixes non-indexed Arcilla exports automatically.
2. **`u16` vs `u32` index selection:** Submeshes with `vertex_count <= 65_535` use `IndexFormat::Uint16` (50% smaller index buffers); larger submeshes use `Uint32`.
3. **Forsyth Linear-Speed Vertex Cache Optimization + Vertex Fetch Reordering:** Reorder triangles for a 32-entry LRU post-transform cache, then reorder vertices in first-use order (remapping indices and morph vertex indices consistently). Pure safe Rust, deterministic tie-breaking by original triangle index.
4. **Shared-Vertex-Buffer LOD Index Chains (`LOD0..LOD2`):**
   - Each submesh stores `lods: Vec<LodRange { index_offset: u32, index_count: u32, max_screen_error_px: u16, min_distance_fx: Fx }>` pointing into the **same** vertex buffer and `INDX` buffer.
   - `LOD0` is always the exact authored mesh.
   - Optional `LOD1` (~50% triangles) and `LOD2` (~25% triangles) are generated in `devtools` via pure-Rust Quadric Error Metric (QEM) edge-collapse restricted to existing vertex indices (so LODs reuse `LOD0`'s vertex buffer with **zero extra vertex VRAM**, preserve boundary/UV/material seams, and preserve bone-palette membership on skinned meshes). A collapse is refused when it would visibly move vertex colours or UVs across the surface, so painted meshes keep more triangles and may get no coarser level.
   - Controlled in `assets.json` (default: enabled for meshes with `>= 500` triangles, opt-out via `"lods": false` or custom triangle ratios).
   - At draw time, `Renderer3d` picks the coarsest LOD whose projected screen-space error stays below the active `Quality` budget. The distance is measured from the eye to the submesh's own centre, placed by the instance (and by its bones when skinned), and divided by the instance's largest scale. An orthographic camera uses its `half_height` in place of distance. Simulation never sees LODs.

---

### 5.4 Sparse Quantized Morph Targets

Instead of dense `Vec<[u32; 3]>` arrays for every vertex:
- Each morph target in `MRPH` stores:
  - `name: String` (stored in `META` so `ModelAsset3d::decode_l3d` has names without parsing `MRPH`)
  - `pos_scale: [u32; 3]` (IEEE-754 f32 bit words = `max_abs_delta / 32767.0` per axis, stored as `u32` in float-free `assets3d`)
  - `nrm_scale: [u32; 3]` (`[0; 3]` when no normal deltas)
  - `tan_scale: [u32; 3]` (`[0; 3]` when no tangent deltas)
  - `entries: Vec<SparseMorphDelta>`: sorted by `vertex_index: u32`, containing only vertices where any delta exceeds `1e-5`:
    - `vertex_index: u32`
    - `dpos: [i16; 3]`
    - `dnrm: [i16; 3]` (present only if target has normal deltas)
    - `dtan: [i16; 3]` (present only if target has tangent deltas)
- **RAM & CPU wins:**
  - Submeshes with `morph_targets.is_empty()` **never allocate `CachedSubmesh3d::base_vertices`** (saves 100% of CPU vertex RAM for static props and non-morphed characters).
  - For morphed submeshes, `CachedSubmesh3d` stores compact decoded base-vertex data only for that submesh, and `blend_morph_vertices` iterates **only over `mt.entries`** (touching only affected vertices and re-encoding `qtangent` only for vertices in a dirty bitset).

---

### 5.5 Skeleton & Animation Clip Compression (Inside `SIM0`)

Because `skel3d` is deterministic fixed-point, all animation compression is **integer-exact and float-free** inside `assets3d`:
1. **Topologically pre-sorted bone trees:** `devtools` validates and topologically sorts every skin's joints (`parent < index`, matching `SkeletonData3d::new`'s Kahn order) before writing `SIM0`. `SkeletonData3d::from_sim` / `from_model` verifies `parent < index` in O(N) with zero sorting allocation on load.
2. **Delta-encoded timestamps (`u32` deltas in microseconds):** Store `first_us: u64` + `Vec<u32>` deltas (falls back to `u64` only if any gap `> u32::MAX` ≈ 71 minutes). Cuts timestamp storage by 50%.
3. **Smallest-three quantized rotations (8 bytes per key instead of 16):**
   - For `RawTrackKind3d::Rotation` key values: drop the largest-magnitude component `k ∈ 0..4` (making it positive via canonical quaternion sign), store the remaining 3 components scaled from `[-1/√2, +1/√2]` into `i16` (`[-32767, +32767]`, precision ≈ `0.0012°`), plus the 2-bit index `k` packed into 8 bytes (`[i16; 3]` + `u16` tag).
   - Decompression in `assets3d` reconstructs the dropped component using `fixed`'s deterministic integer `isqrt` (`Q2.30`) — 100% float-free and identical on every CPU architecture.
   - `CubicSpline` tangent arrays retain exact `i32` / `Fx` storage to avoid distorting Hermite derivatives.
4. **Lossless/near-lossless keyframe pruning (cook time):** `devtools` drops redundant linear keyframes that lie strictly on the linear/slerp interpolation of their neighbors within `<= 1` LSB of `Fx` precision — zero gameplay or visual drift.

---

### 5.6 Pre-Mipped & Hardware Block-Compressed Textures (`TEXD`)

#### Texture Formats & Channel Packing

Every texture descriptor in `META` declares `TexFormat` (`u8`), `MipKind` (`u8`), `width: u16`, `height: u16`, `mip_count: u8`, and per-mip byte offset/length inside `TEXD`:

| `TexFormat` | bpp | `wgpu::TextureFormat` | Use Case | Target Profile |
|---|---:|---|---|---|
| `Rgba8Srgb` | 32 | `Rgba8UnormSrgb` | Base color / emissive fallback | `Portable` |
| `Rgba8` | 32 | `Rgba8Unorm` | Linear RGBA fallback | `Portable` |
| `Rg8` | 16 | `Rg8Unorm` | 2-channel Normal (XY) or MR (RG) | `Portable` |
| `R8` | 8 | `R8Unorm` | Single-channel Occlusion (AO) | `Portable` |
| `Bc1Srgb` | 4 | `Bc1RgbaUnormSrgb` | Opaque Base Color & Emissive (**8× smaller**) | `DesktopBc` |
| `Bc3Srgb` | 8 | `Bc3RgbaUnormSrgb` | Cutout and smooth-alpha Base Color (**4× smaller**) | `DesktopBc` |
| `Bc4` | 4 | `Bc4RUnorm` | Single-channel AO (**8× smaller**) | `DesktopBc` |
| `Bc5` | 8 | `Bc5RgUnorm` | 2-channel Normal (XY) or MR (RG) (**4× smaller**) | `DesktopBc` |
| `Etc2Rgb8Srgb` | 4 | `Etc2Rgb8UnormSrgb` | Opaque Base Color & Emissive (**8× smaller**) | `MobileEtc2` |
| `Etc2Rgb8A1Srgb` | 4 | `Etc2Rgb8A1UnormSrgb` | Decoded, but not written by the cooker: 1-bit alpha ignores a material's cutoff | `MobileEtc2` |
| `Etc2Rgba8Srgb` | 8 | `Etc2Rgba8UnormSrgb` | Cutout and smooth-alpha Base Color (**4× smaller**) | `MobileEtc2` |
| `EacR11` | 4 | `EacR11Unorm` | Single-channel AO (**8× smaller**) | `MobileEtc2` |
| `EacRg11` | 8 | `EacRg11Unorm` | 2-channel Normal (XY) or MR (RG) (**4× smaller**) | `MobileEtc2` |

#### Offline Cooking Pipeline & Encoder Quality Tier (`crates/devtools`)
1. **Usage-aware texture specialization:** Inspect material slots referencing each image (`base_color`, `normal`, `metallic_roughness`, `occlusion`, `emissive`) and alpha mode (`Opaque`, `Mask`, `Blend`). If one image is shared across packed ORM slots (`occlusion_tex` + `metallic_roughness_tex`), keep it as a single shared ORM texture (`Rgba8`/`Bc1`/`Etc2Rgb8` with `R=AO, G=Roughness, B=Metallic` — zero duplicate storage); when separate, pack AO into 1-channel (`R8`/`Bc4`/`EacR11`) and normals / MR into 2-channel (`Rg8`/`Bc5`/`EacRg11`). An image used both as colour and as data is stored twice, once sRGB and once linear, because a texture has one format.
2. **Default resolution caps per profile *(Engineer Call)*:** Overridable per model in `assets.json` (`"max_texture_size"`):
   - **`Portable` (repo default & `build_web`):** `2048` (reuses tracked packs directly on Web with zero extra staging step and preserves existing `samples` visual goldens; games targeting ultra-light Web bundles can set `"max_texture_size": 1024` in `assets.json`).
   - **`DesktopBc` (`build_linux`, `build_windows`, `build_apple` macOS):** `2048`.
   - **`MobileEtc2` (`build_apple` iOS, `build_android`):** `1024` (4× fewer texels on constrained mobile GPUs on top of 4×–8× ETC2/EAC compression).
3. **Offline mipmap chain generation:** Move `half_size` (`Color`, `CutOut` alpha-weighted, `Linear`, `Normal` renormalized) from `render/src/d3/models.rs` into `devtools` so all mip levels `0..=ilog2(max(w, h))` are pre-baked at cook time. The sRGB conversions use only correctly rounded operations (no `powf`), so packs are the same bytes on every platform.
4. **Pure-Rust fast heuristic encoders (`crates/devtools/src/tex_encode/`) *(Engineer Call)*:**
   - Deterministic, `#![forbid(unsafe_code)]`, zero external crates, parallelized across 4×4 blocks with `rayon`, producing bit-identical blocks regardless of thread scheduling.
   - **Phase 2 baseline quality tier (fast heuristic, clean architecture):**
     - **BC1/BC3:** Bounding-box + 1-step principal-axis endpoint refinement in RGB565 space + 4-level / 3-level-punchthrough index selection; BC3 adds 8-value interpolated alpha endpoints.
     - **BC4/BC5:** Min/max 8-bit endpoints with 8-level interpolation (and 6-level + 0/255 mode when 0 or 255 extremes exist).
     - **ETC2 RGB8 / RGB8A1 / RGBA8 / EAC R11 / RG11:** ETC2 individual + differential + planar mode search per 4×4 block + EAC 4-bit modifier table / multiplier search for alpha, R11, and RG11.
   - **Quantitative quality floors (tested in CI on PBR albedo, normal, AO, cutout, and smooth gradient fixtures):**
     - **≥ 32 dB PSNR** for BC1/BC3/ETC2 color textures.
     - **≥ 36 dB PSNR** for BC4/BC5/EAC normal and AO maps.
     - **Cook-time budget:** `< 250 ms` per 1024×1024 mip chain on a modern laptop CPU with `rayon` so `cargo xtask assets` stays snappy during iteration.
   - **Zero-wire-change upgrade path:** The `tex_encode` trait accepts an encode quality level so a future `--quality high` mode (cluster-fit BC1/3 + ETC2 T/H modes for ≥38 dB on ultra-smooth stylized gradients) can be added without altering `L3D2` wire bytes or `render`.
   - Non-multiple-of-4 mip levels (`2×2`, `1×1`) pad via edge-clamping into a 4×4 block per standard BCn/ETC2/WebGPU rules.
5. **Disk compression:** Wrap `TEXD` in `miniz_oxide` DEFLATE (`codec = 1`, fixed compression level 6).
6. **`Portable` downloads:** `Portable` stores each texture at full size only, because uncompressed smaller levels add a third to a photograph and double or triple flat art. The renderer makes those levels when it loads the model. The cooker then keeps whichever of `Raw`, `Deflate` and `DeflateRows` (`codec = 2`) is smallest. `DeflateRows` deflates one byte for each stored level (0 plain, 1 left, 2 up, 3 Paeth) and then the texture bytes, with each texel stored as its difference from that neighbour, as in PNG. `raw_len` stays the length of the texture bytes without the added ones.

#### Runtime Upload, `wgpu` Feature Negotiation, & Universal Fallback (`crates/render`)
1. **Opportunistic feature negotiation in `Gpu` (`crates/render/src/gpu.rs` and windowed runners):**
   - Inspect `adapter.features()` before `request_device`. Request `TEXTURE_COMPRESSION_BC` if present and `TEXTURE_COMPRESSION_ETC2` if present, without ever failing if neither is available.
2. **Direct mip upload:** `upload_model` uploads pre-mipped levels directly with `queue.write_texture` (using block-aligned `bytes_per_row = ceil(mip_w / 4) * block_bytes` for compressed formats) — **zero CPU mipmap computation at runtime** for the block-compressed profiles. `Portable` textures are stored at full size only, and their smaller levels are made here.
3. **Pure-Rust fallback block decoder (`crates/render/src/d3/tex_decode.rs`):**
   - If a texture's `TexFormat` is `Bc*` or `Etc2*`/`Eac*` and `gpu.device.features()` lacks that compression feature (e.g., CI `llvmpipe`, or running a Desktop-packed `.l3d` on a phone during dev), decode each mip level in pure safe Rust to `Rgba8Srgb`/`Rgba8`/`Rg8`/`R8` before `write_texture`.
4. **Minimal shader changes (`pbr_textured.wgsl`, `skin.wgsl`):**
   - Use the two existing unused lanes in `DrawUniform3d::tex_flags`:
     - `tex_flags.z > 0.5`: 2-channel tangent-space normal map (`RG8`/`BC5`/`EAC_RG11`) → `nt.xy = sample.rg * 2.0 - 1.0; nt.z = sqrt(max(1.0 - dot(nt.xy, nt.xy), 0.0));`.
     - `tex_flags.w > 0.5`: 2-channel packed metallic-roughness (`RG8`/`BC5`/`EAC_RG11`) → `rough = draw.params.x * mr.r; metal = draw.params.y * mr.g;` (otherwise legacy glTF `mr.g` / `mr.b`).
   - Verified with `render::shader::portable_violations` (zero violations on WebGL2 GLSL ES 3.00).

---

### 5.7 Runtime Upload, Lazy Edges, & Build-Time Staging Without `build.rs`

1. **Lazy wireframe `edge_buffer`:** Remove eager `BTreeSet` edge generation from `upload_model` (`crates/render/src/d3/models.rs`). Store `edge_buffer: Option<Buffer>` and `edge_count: u32` on `CachedSubmesh3d`, and populate it lazily on the first `CapturePass3d::Wireframe` call (from the `EDGE` chunk if present, or by decoding indices once from the `ModelPack` blob). Eliminates the `BTreeSet` allocation & CPU hitch from 100% of gameplay sessions.
2. **Zero-copy vertex/index upload:**
   - Default `VERT`/`INDX`/`MRPH` to **`Deflate` (`codec = 1`)** on `Portable` and `MobileEtc2` (minimizing WASM/mobile download size, inflated into a temporary buffer once during `upload_model` and immediately freed), and **`Raw` (`codec = 0`, 16-byte aligned)** on `DesktopBc` when `stored_len * 100 >= raw_len * 75` so desktop loads pass `&[u8]` slices directly to `dev.create_buffer_init`.
3. **Staged per-profile builds without `build.rs` or dirtying git *(Engineer Call)*:**
   - `devtools::models3d_pack::models_table` emits conditional `include_bytes!` entries into `src/models.rs`:
     ```rust
     #[rustfmt::skip]
     pub static MODELS: linterna::d3::ModelPack = linterna::d3::ModelPack {
         blobs: &[
             #[cfg(not(linterna_model_stage))]
             include_bytes!("../packed/models/crate_oak.l3d"),
             #[cfg(linterna_model_stage)]
             include_bytes!(concat!(env!("LINTERNA_MODEL_STAGE"), "/", env!("CARGO_PKG_NAME"), "/crate_oak.l3d")),
         ],
     };
     ```
   - Why this satisfies every constraint cleanly:
     - **Zero `build.rs` / `proc-macro`** (passes `xtask/src/gate/checks/targets.rs`).
     - **Preserves verbatim `include_bytes!("../packed/models/<name>.l3d")`** (passes immutable `crates/devtools/tests/models3d_assets_pack.rs`).
     - **Zero git churn:** Tracked `packed/models/*.l3d` remain `Portable` (so `cargo test`, `cargo xtask assets --check`, and **`build_web`** work straight out of a clean checkout with zero staging step and zero desktop WebGL2 CPU block-decode hitches).
     - **Release native builds get native block compression:** `build_linux`, `build_windows`, `build_apple` (macOS → `desktop-bc`, iOS → `mobile-etc2`), and `build_android` (`mobile-etc2`) cook profile-specific `.l3d` files into `target/linterna-model-stage/<profile>/<game>/<crate>/`, for the game and every crate it uses that has models, and set `LINTERNA_MODEL_STAGE` to the game's folder there. A crate whose source `.glb` files are missing is staged as it was packed. `--cfg linterna_model_stage` comes from a cargo config file in the stage, passed with `--config`, which cargo adds to the flags a game already has in its config or target variables. Only `RUSTFLAGS` and `CARGO_ENCODED_RUSTFLAGS` make cargo ignore configs, so when either is set the flag is appended to it. The Android script already builds with `RUSTFLAGS`, and takes the flag from `LINTERNA_RUSTFLAGS`. Note: `build_web` uses the tracked `portable` pack directly by default, with an optional `--model-profile` / `--max-texture-size` override if a game opts into a smaller Web texture cap.
   - `assets.json` supports optional per-model tuning under `DetailedModelSpec`:
     ```json
     {
       "path": "art/hero.glb",
       "max_texture_size": 1024,
       "lods": [1.0, 0.5, 0.25],
       "keep_edges": false
     }
     ```

---

## 6. Phased Implementation Roadmap

Each phase breaks into small gated commits (`<= 300` changed engine lines per step per `docs/PROCESS.md`):

- **Phase 1 — `L3D2` Container, Geometry, Morphs, Clips, & Pre-Mipped Portable Textures**
  - `L3D2` header + aligned chunk directory + split `SIM0`/full hashes + `L3dSimBundle` + `L3dView` (`L3D1` read/upload compatibility permanently retained).
  - `SkeletonData3d::from_sim` and `Scene3d::bind_sim` wired into `samples/src/arena_3d.rs`.
  - `Static32` / `StaticUv1_40` / `Skinned44` / `SkinnedUv1_52` vertex layouts + Q-tangent packing/WGSL decoding.
  - Exact vertex welding, `u16`/`u32` index selection, Forsyth vertex-cache + vertex-fetch optimization.
  - Sparse quantized morph targets + dropping `base_vertices` for non-morphed meshes + lazy wireframe `edge_buffer`.
  - Pre-sorted topological bone trees + delta timestamps + smallest-three fixed-point quaternion tracks.
  - Offline mipmap chains (`R8`/`RG8`/`RGBA8`) + `miniz_oxide` chunk compression + `upload_model` direct mip upload.
  - **Milestone proof:** Repack `samples` (`beacon_prop`, `hero_actor`), verify all immutable tests and 3D visual goldens pass unmodified, `portable_violations` empty, and record before/after size + first-draw time.

- **Phase 2 — Pure-Rust Hardware Block Compression (BC1/3/4/5 + ETC2/EAC) & Release Profile Staging**
  - `crates/devtools/src/tex_encode/` pure-Rust deterministic fast-heuristic BC1/3/4/5 and ETC2/EAC encoders (`>= 32 dB` color / `>= 36 dB` data PSNR floors).
  - `crates/render/src/d3/tex_decode.rs` pure-Rust fallback decoders + opportunistic `wgpu` feature requests.
  - `#[cfg(linterna_model_stage)]` codegen in `src/models.rs`, `xtask` `--model-profile`, and release builder staging in `build_linux`, `build_windows`, `build_apple`, and `build_android`.
  - **Milestone proof:** Cross-profile replay test proving `Portable`, `DesktopBc`, and `MobileEtc2` packs produce bit-identical `SIM0` chunks and identical gameplay hashes; PSNR + rendered visual diff checks on hardware and `llvmpipe` fallback.

- **Phase 3 — Shared-Vertex-Buffer LOD Generation & Runtime Selection**
  - Pure-Rust QEM edge-collapse in `devtools` (index-only, seam/palette-preserving) emitting `LOD0..LOD2` ranges.
  - Distance / screen-error LOD selection in `Renderer3d::pack_meshes` and `pack_skinned`.
  - **Milestone proof:** Triangle-count reduction sweep at distance without cracking, popped silhouettes, or altered simulation hashes.

---

## 7. Verification & Acceptance Criteria

Every phase must pass `cargo xtask gate` (with zero protected-edit or answer-key overrides) plus targeted quantitative checks:
- **Determinism:** Packing twice produces byte-identical `.l3d`; `Portable` / `DesktopBc` / `MobileEtc2` packs of the same `.glb` produce identical `sim_sha256`, `sim_fingerprint`, and headless `Session::hash()` across a full 3D replay.
- **Corruption & fuzz resilience:** Truncated headers, bad magic/version, misaligned chunk offsets, overlapping/out-of-bounds chunks, inflate bomb (`raw_len` over 64 MiB, or 1 GiB for `TEXD`), bad `crc32`/`sim_sha256`, and out-of-range vertex/index/LOD/morph/bone indices all return structured `Asset3dError` without panicking or OOMing.
- **Shader portability:** `portable_violations` returns empty on all updated 3D shaders (`pbr_textured.wgsl`, `skin.wgsl`, `aov.rs`, `shadow.wgsl`).
- **Visual fidelity:**
  - `L3D2 Portable` matches existing `L3D1` reference renders within strict golden tolerances (checking mirrored UV normal seams, alpha-cutout mip edges, skinned deformation, and morph targets).
  - `DesktopBc` and `MobileEtc2` textures meet **≥ 32 dB PSNR** (color) and **≥ 36 dB PSNR** (normal/AO), and rendered captures (both native GPU and `llvmpipe` fallback-decoded) show zero broken seams, flipped normals, or alpha fringe regressions.
- **Measured performance wins (recorded in benchmark report):**
  - On-disk `.l3d` size (`L3D1` vs. `L3D2` per profile)
  - Headless `L3dSimBundle::decode` time vs. `L3D1` `decode_l3d`
  - First-draw `upload_model` CPU time (verifying elimination of mipmap + `BTreeSet` hitches)
  - GPU vertex buffer, index buffer, and texture VRAM bytes

---

## 8. Left to the Builder

The following implementation details are intentionally left to the builder's discretion within the constraints above:
- Exact internal Rust module filenames inside `crates/assets3d/src/`, `crates/devtools/src/`, and `crates/render/src/d3/` (subject to Linterna's 300-line file limit).
- Exact Forsyth LRU cache decay/valence score constants and QEM boundary penalty weights (validated against post-transform ACMR and visual silhouette tests).
- Exact `max_screen_error_px` default thresholds for `Quality::Full` vs. `Quality::Reduced`.
- Whether `build_web` exposes an optional `--max-texture-size` CLI flag in Phase 2 or relies solely on `assets.json` per-model overrides.
