# 3D Track 4: Clean-Room `.glb` Asset Pipeline and PBR Rendering Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a zero-new-dependency, float-free `.glb` / `.l3d` asset pipeline (`crates/assets3d` + `cargo xtask assets`) and textured metallic-roughness PBR + normal/AO/emissive rendering in `crates/render`, engineered for seamless round-trip fidelity with Arcilla (`../render`).

**Architecture:** `"assets3d"` is already pre-registered in `FLOAT_FREE_CRATES` by Track 1 (`D3-G`). `crates/assets3d` validates Khronos glTF 2.0 `.glb` wire chunks, accessor bounds, and node graphs using only approved crates (`serde`, `serde_json`, `bytemuck`, `png`, `sha2`, `thiserror`), extracts simulation metadata (AABBs, collider hulls, rest-forward `+Z`->`-Z` normalized transforms, `Socket3d` landmarks, `EquipmentSet3d` groups, bone bind trees, animation clips) via `fixed::ieee754` for BIN words and `fixed` decimal parsing for JSON numbers, and serializes compact `.l3d` runtime blobs. `crates/devtools` adds pack-time tangent generation, >64-bone submesh partitioning, and `assets.json` `"models"` codegen; `crates/render` uploads `.l3d` meshes and PBR texture maps (`base_color`, `normal`, `metallic_roughness`, `occlusion`, `emissive` + `KHR_texture_transform`) within the WebGL2 portable shader profile.

**Tech Stack:** Safe Rust 2024 (`#![forbid(unsafe_code)]`), `fixed`, `game`, `assets3d`, `devtools`, `render` (`wgpu` 30, `naga` 30), `png`, `bytemuck`.

**Spec:** `docs/superpowers/specs/2026-12-22-25d-3d-architecture-design.md`

## Global Constraints

- Prerequisites: Tracks 1 (including `D3-G` + `GATE_EPOCH` bump), 2, and 3 merged to `develop`.
- Zero new third-party crates; `assets3d` contains zero `f32`/`f64` tokens (uses `fixed::ieee754_u32_to_fx` / `ieee754_u32_to_q30` / `ieee754_u32_to_micros` for simulation extracts from BIN accessors, `Fx::from_decimal` / `fixed::decimal_scaled` on raw number text for everything in the JSON chunk, and stores GPU vertex float words as `u32` IEEE-754 bit patterns!).
- **Arcilla `.glb` contract:** Default model rest-front when `extras.renderForward` is absent is `+Z` (Khronos glTF 2.0 Section 3.4 & Arcilla `ForwardAxis::PositiveZ`), baked once into Linterna `-Z` forward at pack/import time; support indexed and non-indexed (`primitive.indices` omitted when `vertex_count % 3 == 0`) `TRIANGLES` primitives, `skeleton_path` wrapper chains, `primitive.extras.{renderPartName, renderPartOrder}`, and up to 256 authored morph targets per mesh (dense, omitted-`bufferView` zero, and `accessor.sparse` `5121`/`5123`/`5125` deltas including `TANGENT`); fail hard on unknown `extensionsRequired`; cleanly degrade optional `extensionsUsed` (`KHR_materials_ior`, `specular`, `clearcoat`, `transmission`, `sheen`, `KHR_lights_punctual`, `TEXCOORD_1`, plus any non-required `extensionsUsed` entry when `strict_extensions` is false).
- Every step changes at most **300 lines** of non-test source. No em dashes or emojis.

## Review Focus

- Malformed or hostile `.glb` inputs (truncated BIN chunk, `byteOffset + byteLength` integer overflow in `u32`/`usize`, out-of-bounds indices, cyclic node hierarchy, non-unit quaternions, `NaN` vertex positions): must fail cleanly with typed `Asset3dError` and never panic or OOM; pinned in Tasks 1 and 2 (`glb_validator_rejects_overflowing_accessors_cycles_and_nan_vertices`).
- Rest-forward `+Z` -> `-Z` normalization across vertices, normals, tangents (`tangent.w` handedness preserved!), `node.extras.renderLandmark` + `node.matrix` sockets, and collider children: a character authored facing `+Z` with a right-hand weapon socket at `(+0.4, 1.0, +0.2)` must face `-Z` at `QuatFx::IDENTITY` with its right-hand socket at `(-0.4, 1.0, -0.2)` (180-degree `+Y` turn, determinant `+1`, never a mirror reflection!); pinned in Task 3 (`rest_forward_normalization_rotates_without_mirroring_handedness`).
- Arcilla `.glb` files carrying `extensionsUsed: ["KHR_materials_ior", "KHR_materials_specular", "KHR_materials_clearcoat", "KHR_lights_punctual"]`, `TEXCOORD_1`, non-indexed `TRIANGLES` primitives, and 24 morph targets (`mesh.extras.targetNames`) encoded across dense, omitted-`bufferView` zero, and `accessor.sparse` delta accessors with `TANGENT` deltas: must import cleanly without failing, whereas `extensionsRequired: ["EXT_meshopt_compression"]` fails loudly naming `"EXT_meshopt_compression"`; pinned in Task 4 (`arcilla_extensions_and_256_morph_targets_import_while_unknown_required_fails`).
- Submesh partitioning when a character skin references 90 bones: triangles straddling >64 bones must partition into `<= 64`-bone draw submeshes with remapped `JOINTS_0` (`0..64`) so every submesh draws identically without exceeding WebGL2 uniform limits; and equipment toggles must still hide exactly the same triangles afterwards; pinned in Task 6 (`skin_partitioner_splits_90_bone_mesh_into_valid_64_bone_batches`, `equipment_groups_survive_partitioning`).
- Skinned characters authored facing `+Z`: bones, inverse binds, animation keys and vertices must all take the same forward turn, so the skinned mesh at rest equals the turned mesh; pinned in Task 4b (`skins_and_clips_take_the_forward_turn_with_the_mesh`).
- `+Y`-up tangent-space normal map orientation and `KHR_texture_transform` UV scale/offset/rotation: lighting a `.glb` quad from `+X` vs `+Y` must brighten the `+R` and `+G` normal-map slopes respectively (matching Arcilla's `flip_normal_y` GLB convention); pinned in Task 8 (`pbr_normal_map_and_uv_transform_match_gltf_plus_y_convention`).

## File Structure

- Create: `crates/assets3d/Cargo.toml`, `crates/assets3d/src/lib.rs`, `crates/assets3d/src/wire.rs`, `crates/assets3d/src/schema.rs`, `crates/assets3d/src/validate.rs`, `crates/assets3d/src/extract.rs`, `crates/assets3d/src/material.rs`, `crates/assets3d/src/animation.rs`, `crates/assets3d/src/l3d.rs`
- Create: `crates/devtools/src/models3d.rs`, `crates/devtools/src/models3d_pack.rs`
- Modify: `crates/devtools/src/assets.rs`, `crates/devtools/src/lib.rs`, `crates/devtools/Cargo.toml`
- Create: `crates/render/src/d3/models.rs`, `crates/render/src/d3/pbr_textured.wgsl`
- Modify: `crates/render/src/d3/mod.rs`, `crates/render/Cargo.toml`, `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`

---

### Task 1: `crates/assets3d` `.glb` Wire Chunk Parser and JSON Schema (`[A3-1a]`)

**Files:**
- Create: `crates/assets3d/Cargo.toml`, `crates/assets3d/src/lib.rs`, `crates/assets3d/src/wire.rs`, `crates/assets3d/src/schema.rs`
- Test: `crates/assets3d/tests/glb_wire.rs`

**Interfaces:**
- Consumes: `fixed::ieee754_u32_to_fx`, `serde`, `serde_json`, `png`, `sha2`, `thiserror`
- Produces:
  - `pub enum Asset3dError` (wire header mismatch, chunk length overflow, missing JSON/BIN chunk, malformed JSON)
  - `pub struct RawGlbChunks<'a> { pub root: GlbJsonRoot, pub bin: &'a [u8] }` and `pub fn parse_glb_chunks(bytes: &[u8]) -> Result<RawGlbChunks<'_>, Asset3dError>` (`<= 210` lines)
- Gate flag: `--allow-new-member assets3d`

- [ ] **Step 1: Write failing test `crates/assets3d/tests/glb_wire.rs`**

```rust
use assets3d::{Asset3dError, parse_glb_chunks};

#[test]
fn glb_wire_rejects_bad_magic_and_truncated_chunk_lengths() {
    assert!(matches!(parse_glb_chunks(b"not_a_glb_12"), Err(Asset3dError::BadMagic)));
    let mut truncated = Vec::from(*b"glTF");
    truncated.extend_from_slice(&2u32.to_le_bytes());
    truncated.extend_from_slice(&100u32.to_le_bytes());
    assert!(matches!(parse_glb_chunks(&truncated), Err(Asset3dError::LengthMismatch)));
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d`, expect FAIL**
- [ ] **Step 3: Implement `wire.rs` (12-byte GLB header `0x46546C67`, version 2, checked `usize` chunk slicing) and `schema.rs` (`GlbJsonRoot` structs including `asset.extras`, `scene.extras`, `node.matrix`, `node.extras`, `mesh.extras`, `primitive.indices: Option<u32>`, `primitive.extras` (`renderPartName`, `renderPartOrder`), `accessor.buffer_view: Option<u32>`, and `accessor.sparse: Option<GlbAccessorSparse>`). Every non-integer JSON number (`node.translation`, `rotation`, `scale`, `matrix`, `weights`, material factors, `KHR_texture_transform` values) is a `JsonDecimal(Box<serde_json::value::RawValue>)`, which keeps the number's text (`serde_json` with `features = ["raw_value"]`) and has `to_fx()` (`Fx::from_decimal`) and `to_q30()` (`decimal_scaled(text, 1 << 30)`, checked into `i32`), so no `f64` ever appears. `RawValue` does not work under `#[serde(flatten)]` or untagged enums, so the schema uses neither around these fields**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-1a] Create crates/assets3d with clean-room GLB chunk parser and JSON schema`**

---

### Task 2: Accessor Bounds, Node DAG Cycle, and NaN Graph Validator (`[A3-1b]`)

**Files:**
- Create: `crates/assets3d/src/validate.rs`
- Modify: `crates/assets3d/src/lib.rs`
- Test: `crates/assets3d/tests/glb_validation.rs`

**Interfaces:**
- Consumes: `RawGlbChunks`, `JsonDecimal`, `fixed::ieee754_u32_to_fx`
- Produces:
  - `pub struct ParsedGlb<'a> { pub root: GlbJsonRoot, pub bin: &'a [u8] }`
  - `pub fn parse_and_validate_glb(bytes: &[u8]) -> Result<ParsedGlb<'_>, Asset3dError>` checking `byteOffset + byteLength` via `checked_add` on dense and `accessor.sparse` (`indices` `5121`/`5123`/`5125` and `values`) bufferViews, omitted-`bufferView` zero-initialized accessors, sparse index `< accessor.count`, indexed triangle index bounds and non-indexed `TRIANGLES` (`primitive.indices == None` requiring `vertex_count > 0 && vertex_count % 3 == 0`), node parent DAG acyclicity, unit quaternion bounds (from the node's decimal text), and finite `POSITION` words (`<= 240` lines)

- [ ] **Step 1: Write failing test `crates/assets3d/tests/glb_validation.rs`**

Build minimal two-chunk GLB byte vectors via a test helper `pack_test_glb(json: serde_json::Value, bin: &[u8]) -> Vec<u8>` and assert `parse_and_validate_glb` returns:
- `Err(Asset3dError::BufferBoundsOverflow)` when `bufferViews[0]` has `byteOffset: u32::MAX - 4` and `byteLength: 16`
- `Err(Asset3dError::NodeCycle)` when `nodes[0].children == [1]` and `nodes[1].children == [0]`
- `Err(Asset3dError::NonFiniteVertex)` when a `POSITION` accessor contains quiet-NaN word `0x7FC0_0000`
- `Err(Asset3dError::IndexOutOfBounds)` when a triangle `INDICES` accessor references vertex index `4` on a 3-vertex mesh or an `accessor.sparse` index equals `accessor.count`
- `Ok(_)` on a valid non-indexed `TRIANGLES` primitive (`indices` omitted, 3 vertices) and `Err(Asset3dError::InvalidTriangleCount)` when `indices` is omitted on a 4-vertex `TRIANGLES` primitive

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d --test glb_validation`, expect FAIL**
- [ ] **Step 3: Implement `validate.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-1b] Add checked accessor bounds, DAG cycle, and finite-vertex GLB validator`**

---

### Task 3: Arcilla Wire Schema, `node.matrix`, and `-Z` Rest-Forward Extraction (`[A3-2]`)

**Files:**
- Create: `crates/assets3d/src/extract.rs`
- Modify: `crates/assets3d/src/lib.rs`
- Test: `crates/assets3d/tests/sim_extract_and_forward.rs`

**Interfaces:**
- Consumes: `ParsedGlb`, `fixed::{Aabb3, Affine3, Fx, QuatFx, Vec3Fx, ieee754_u32_to_fx, ieee754_u32_to_q30}`, `JsonDecimal`
- Produces:
  - `pub enum AuthoredForward { PosZ, NegZ, PosX, NegX }` (read from `asset.extras["renderForward"]` and `scenes[active_scene].extras["renderForward"]`, failing with `Asset3dError::ConflictingForward` if both exist and disagree, defaulting to `PosZ` when omitted)
  - Float-free decomposition of both node TRS (`translation`/`rotation`/`scale`) and 16-number column-major `node.matrix` arrays, all read from decimal text through `JsonDecimal` (translations and scales as `Fx`; rotations and the matrix's 3x3 part at Q2.30 in `i64`), across full node ancestor chains (handling Arcilla `skeleton_path` wrapper container nodes above character rigs, meshes, and landmarks) into `(Vec3Fx, QuatFx, Vec3Fx)`
  - `pub struct Socket3d { pub name: String, pub bone: Option<u16>, pub local_pos: Vec3Fx, pub local_rot: QuatFx }` (parsed from `node.extras.renderLandmark` + `node.matrix` and `socket:*` nodes)
  - `pub struct EquipmentSet3d { pub id: String, pub parts: Vec<String>, pub group: u8 }` (unifying Arcilla's multi-mesh character exports: `"character"`, `"character_static"`, per-equipment-mesh nodes carrying `node.extras.renderEquipment: { "id", "parts" }`, and split-material primitive `extras.{renderPartName, renderPartOrder}`). Every submesh stores its `group: u8`: 0 for the body, then one per equipment id in file order. `group_mask: u64` in `DrawItem3d::SkinnedMesh` has bit `group`, so the number of submeshes is unlimited and later splitting never changes a mask. More than 64 groups fails with `Asset3dError::TooManyEquipmentGroups { count }`
  - `pub struct ExtractedCollider3d { pub name: String, pub kind: ColliderTag3d, pub aabb: Aabb3, pub hull_points: Vec<Vec3Fx> }` and `pub fn extract_model_sim(glb: &ParsedGlb<'_>) -> Result<ModelSimData, Asset3dError>`

- [ ] **Step 1: Write failing test `crates/assets3d/tests/sim_extract_and_forward.rs`**

Include `rest_forward_normalization_rotates_without_mirroring_handedness` (testing default `+Z`, explicit `renderForward: "-Z"`, and `"+X"` across vertex bounds, `GlbLandmark` sockets, and `*-convex` colliders; the landmark uses `"matrix"` with values such as `0.4` and `1e-1`, checked against `Fx::from_decimal`), and `equipment_groups_over_64_fail_by_name` (64 groups with 80 submeshes import, 65 groups fail).

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d --test sim_extract_and_forward`, expect FAIL**
- [ ] **Step 3: Implement `extract.rs` using exact integer IEEE-754 decoding for BIN accessors, `JsonDecimal` for node transforms, and integer bit-flip sign negation (`bits ^ 0x8000_0000` for non-zero IEEE-754 `x` and `z` on `+Z`->`-Z` 180-degree `+Y` rotation, keeping `tangent.w` unchanged!)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-2] Extract float-free colliders, Arcilla sockets, and -Z normalized bounds`**

---

### Task 4: Material, Texture, Morph Target (`mesh.extras.targetNames`), and Extension Extraction (`[A3-3]`)

**Files:**
- Create: `crates/assets3d/src/material.rs`
- Modify: `crates/assets3d/src/lib.rs`
- Test: `crates/assets3d/tests/materials_and_extensions.rs`

**Interfaces:**
- Consumes: `ParsedGlb`, `png`
- Produces:
  - `pub struct MaterialAsset3d` (`base_color: Rgba`, `metallic: u8`, `roughness: u8`, `emissive: Rgba`, `emissive_strength: Fx`, `alpha_mode: AlphaMode3d`, `double_sided: bool`, `unlit: bool`, `uv_transform: UvTransform3d`, texture indices for `base_color_tex`, `normal_tex`, `metallic_roughness_tex`, `occlusion_tex`, `emissive_tex`)
  - `pub struct MorphTargetAsset3d` (up to 256 unified morph targets across multi-mesh character exports, reading names from `mesh.extras.targetNames` and expanding dense, omitted-`bufferView` zero-filled, and `accessor.sparse` `5121`/`5123`/`5125` `POSITION`/`NORMAL` delta `u32` words while consuming/validating optional `TANGENT` deltas, matching Arcilla's `pack_morph_delta_accessor` and `morph_stream`)
  - `pub struct ImportDiagnostics { pub degraded_extensions: Vec<String>, pub punctual_lights: Vec<PunctualLightAsset3d> }` (degrading `KHR_materials_ior`, `KHR_materials_specular`, `KHR_materials_clearcoat`, `KHR_materials_transmission`, `KHR_materials_sheen`, `KHR_lights_punctual`, and any other extension present only in `extensionsUsed` and absent from `extensionsRequired` when `strict_extensions` is false)

- [ ] **Step 1: Write failing test `crates/assets3d/tests/materials_and_extensions.rs`**

Include `arcilla_extensions_and_256_morph_targets_import_while_unknown_required_fails` (covering `KHR_materials_specular`, omitted-`bufferView` zero morph deltas, `accessor.sparse` `UNSIGNED_SHORT` and `UNSIGNED_INT` morph deltas, `skeleton_path` wrapper nodes, and `renderPartName`/`renderPartOrder`) plus embedded PNG decode validation (`png::Decoder` rejecting corrupt/oversized textures > 4096x4096).

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d --test materials_and_extensions`, expect FAIL**
- [ ] **Step 3: Implement `material.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-3] Decode glTF PBR materials, PNG textures, 256 morphs, and Arcilla extensions`**

---

### Task 4b: Skins and Animation Clips (`[A3-3b]`)

**Files:**
- Create: `crates/assets3d/src/animation.rs`
- Modify: `crates/assets3d/src/lib.rs`
- Test: `crates/assets3d/tests/skins_and_clips.rs`

**Interfaces:**
- Consumes: `ParsedGlb`, `AuthoredForward`, `fixed::{ieee754_u32_to_fx, ieee754_u32_to_q30, ieee754_u32_to_micros, ieee754_le_quat, Affine3}`
- Produces:
  - `pub struct SkinBindAsset3d { pub name: String, pub joints: Vec<JointAsset3d>, pub root_transform: Affine3 }` and `pub struct JointAsset3d { pub name: String, pub parent: Option<u16>, pub rest_pos: Vec3Fx, pub rest_rot: QuatFx, pub rest_scale: Vec3Fx, pub inverse_bind: Affine3 }`, in the order of glTF `skin.joints` so `JOINTS_0` stays valid; `parent` is the nearest ancestor that is a joint, and `root_transform` holds the static wrapper nodes above the root (Arcilla's `skeleton_path`). A missing `inverseBindMatrices` means identity
  - `pub struct RawClipAsset3d { pub name: String, pub duration_us: u64, pub tracks: Vec<RawTrack3d>, pub events: Vec<RawEvent3d> }`, `pub enum RawTrackKind3d { Translation(Vec<Vec3Fx>), Rotation(Vec<QuatFx>), Scale(Vec<Vec3Fx>), Weights { targets: u16, values: Vec<Fx> } }`, `pub struct RawTrack3d { pub joint: u16, pub interp: RawInterp3d, pub times_us: Vec<u64>, pub values: RawTrackKind3d, pub tangents: Option<RawTangents3d> }`, `pub struct RawEvent3d { pub time_us: u64, pub name: String }`. `events` is always empty here: glTF has no event keys, so `[A3-6]` fills it from `assets.json`
  - `pub fn extract_skins_and_clips(glb: &ParsedGlb<'_>, forward: AuthoredForward) -> Result<(Vec<SkinBindAsset3d>, Vec<RawClipAsset3d>), Asset3dError>`. It reads normalized integer and `FLOAT` rotation and weight outputs, `STEP`, `LINEAR` and `CUBICSPLINE` samplers, and applies the forward turn `R` by conjugation (`R * M * R^-1`) to rest transforms, inverse binds, `root_transform` and every key and tangent, matching the vertices turned in `[A3-2]`
  - Errors by name for a joint listed twice, key times that do not increase, and output counts that do not match the input; a channel that targets a node outside the skin and its meshes is skipped and reported in `ImportDiagnostics` (`<= 280` lines)

- [ ] **Step 1: Write failing test `crates/assets3d/tests/skins_and_clips.rs`**

Build the `.glb` bytes with a private helper in this file (existing test files, `glb_validation.rs` included, are frozen). Include:
- `skins_and_clips_take_the_forward_turn_with_the_mesh`: a two-joint arm authored facing `+Z` under a translated wrapper node. For every joint, `root_transform`, the rest chain and `inverse_bind` compose to identity within 4 raw `Fx` units, and joint 1 rests at the authored point turned 180 degrees about `+Y`. A translation key `(1, 2, 3)` reads back as `(-1, 2, -3)`, and a 90 degree turn about authored `+X` becomes one about `-X`
- `clip_samplers_decode_all_interpolations`: `STEP`, `LINEAR` and `CUBICSPLINE` tracks with keys at 0, 0.1 and 0.5 seconds give `times_us == [0, 100_000, 500_000]`, cubic tangents are kept, and a 2-target weights track keeps its layout
- `clip_errors_name_the_problem`: repeated key times, a short output accessor and a duplicate joint each return their own error

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d --test skins_and_clips`, expect FAIL**
- [ ] **Step 3: Implement `animation.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-3b] Extract glTF skins and animation clips in fixed point`**

---

### Task 5: Deterministic `.l3d` Binary Runtime Format with 7-Attribute Vertex Layout (`[A3-4]`)

**Files:**
- Create: `crates/assets3d/src/l3d.rs`
- Modify: `crates/assets3d/src/lib.rs`
- Test: `crates/assets3d/tests/l3d_roundtrip.rs`

**Interfaces:**
- Consumes: `ModelSimData`, `MaterialAsset3d`, `MorphTargetAsset3d`, `SkinBindAsset3d`, `RawClipAsset3d`
- Produces:
  - `pub const L3D_MAGIC: [u8; 4] = *b"L3D1";`
  - `#[repr(C)] pub struct L3dVertexWords { pub pos: [u32; 3], pub normal: [u32; 3], pub uv0: [u32; 2], pub tangent: [u32; 4], pub color_rgba8: u32, pub uv1: [u32; 2], pub joints_u8x4: u32, pub weights_unorm16x4: [u32; 2] }` (72 bytes, zero `f32` tokens in `assets3d`, carrying `COLOR_0`, `TEXCOORD_1`, `JOINTS_0`, and `WEIGHTS_0` within 7 GPU `@location`s)
  - `pub struct ModelAsset3d` (`fingerprint: [u8; 32]`, `sim: ModelSimData`, `submeshes: Vec<SubmeshAsset3d>` (each with its equipment `group: u8`), `materials: Vec<MaterialAsset3d>`, `textures: Vec<DecodedTexture3d>`, `skins: Vec<SkinBindAsset3d>`, `clips: Vec<RawClipAsset3d>`)
  - `ModelAsset3d::{from_glb_bytes(&[u8]) -> Result<(Self, ImportDiagnostics), Asset3dError>, encode_l3d(&self) -> Vec<u8>, decode_l3d(&[u8]) -> Result<Self, Asset3dError>}`

- [ ] **Step 1: Write failing test `crates/assets3d/tests/l3d_roundtrip.rs`**

Assert `encode_l3d` is deterministic byte-for-byte, `decode_l3d` round-trips `ModelAsset3d` identically (from an animated, skinned `.glb`, so `skins` and `clips` are not empty; and with a `RawEvent3d` added to a clip), and truncated/corrupted `.l3d` bytes fail cleanly without panicking.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d --test l3d_roundtrip`, expect FAIL**
- [ ] **Step 3: Implement `l3d.rs` little-endian chunked binary codec with SHA-256 content fingerprint**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-4] Add deterministic L3D1 runtime binary codec for 3D models`**

---

### Task 6: Pack-Time Tangent Generation and 64-Bone Submesh Partitioning (`[A3-5]`)

**Files:**
- Create: `crates/devtools/src/models3d.rs`
- Modify: `crates/devtools/src/lib.rs`, `crates/devtools/Cargo.toml`
- Test: `crates/devtools/tests/models3d_partition.rs`, `crates/devtools/tests/suite/main.rs`

**Interfaces:**
- Consumes: `assets3d::ModelAsset3d`
- Produces:
  - `pub fn prepare_model_for_pack(model: &mut ModelAsset3d) -> Result<(), Asset3dError>` (generates smooth/flat normals when missing, Lengyel/MikkTSpace-compatible orthonormal tangents when `normal_tex` is present and `TANGENT` is absent, and partitions any skinned submesh using `> 64` joints into `<= 64`-joint `SubmeshAsset3d` batches with `bone_palette: Vec<u16>` and remapped `JOINTS_0` indices `0..64`; each batch copies its source submesh's equipment `group`, so no mask has to change)
- Gate flag: `--allow-protected-edits crates/devtools/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/devtools/tests/models3d_partition.rs` and append `mod models3d_partition` to `crates/devtools/tests/suite/main.rs`**

Include `skin_partitioner_splits_90_bone_mesh_into_valid_64_bone_batches`, a missing-tangent synthesis check, and `equipment_groups_survive_partitioning`: a 90-bone body (group 0) splits in two and a sword (group 1) follows it; the submeshes left with bit 1 cleared must hold exactly the body's triangles, and with only bit 1 set exactly the sword's.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p devtools --test devtools_tests -- models3d_partition::`, expect FAIL**
- [ ] **Step 3: Implement `crates/devtools/src/models3d.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p devtools && cargo clippy -p devtools --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-5] Add pack-time tangent synthesis and 64-bone skin submesh partitioning`**

---

### Task 7: `cargo xtask assets` `"models"` Packing, `ModelPack` Codegen, and `linterna::assets3d` (`[A3-6]`)

**Files:**
- Create: `crates/devtools/src/models3d_pack.rs`
- Modify: `crates/devtools/src/assets.rs`, `crates/devtools/src/lib.rs`, `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`
- Test: `crates/devtools/tests/models3d_assets_pack.rs`, `crates/devtools/tests/suite/main.rs`

**Interfaces:**
- Consumes: `assets.json` optional `"models"` map (`#[serde(default)]` added to `Manifest::images` in `crates/devtools/src/assets.rs` so pure-3D manifests without `"images"` parse cleanly). A value is a path or `{ "path": "art/hero.glb", "events": { "run": [{ "time": "0.25", "name": "footstep" }] }, "strict_extensions": false, "ignore": [] }`; also `game::d3::{Mesh3dId, ModelPack}`
- Produces:
  - Packed `.l3d` files and generated `src/models.rs` embedding `pub static MODELS: linterna::d3::ModelPack = linterna::d3::ModelPack { blobs: &[include_bytes!(...)] };` and `pub const CRATE_OAK: linterna::d3::Mesh3dId = linterna::d3::Mesh3dId { pack: &MODELS, index: 0 };`, checked by `cargo xtask assets --check`, leaving 2D games without `"models"` byte-identical
  - Frame events from `"events"` written into the matching `RawClipAsset3d::events`, sorted by time (`decimal_scaled(time, 1_000_000)`) then name; an unknown clip name or a time past the clip's end is an error that lists the model's clips
  - `assets3d` re-exported under `linterna`'s `d3` feature (`d3 = ["runtime?/d3", "dep:scene3d", "dep:assets3d"]`, not in `default`)
- Gate flag: `--allow-protected-edits crates/linterna/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/devtools/tests/models3d_assets_pack.rs` and append `mod models3d_assets_pack` to `crates/devtools/tests/suite/main.rs`**

Assert packing a temp project whose `assets.json` contains ONLY `"models": { "crate_oak": "art/crate_oak.glb" }` (omitting `"images"`) writes a deterministic `.l3d` output and `src/models.rs` with `MODELS: linterna::d3::ModelPack` and `CRATE_OAK: linterna::d3::Mesh3dId`, passes `--check` on re-run, and leaves existing 2D-only `assets.json` codegen byte-for-byte unchanged. Assert an animated model with a `footstep` event at `"0.25"` decodes from its `.l3d` with that event at `250_000` microseconds in the right clip, and that an unknown clip name fails and lists the clips.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p devtools --test devtools_tests -- models3d_assets_pack::`, expect FAIL**
- [ ] **Step 3: Implement `models3d_pack.rs` and hook into `devtools::assets`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p devtools && cargo clippy -p devtools --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-6] Pack .glb models into .l3d and generated models.rs in cargo xtask assets`**

---

### Task 8: Lazy `ModelPack` GPU Upload and Textured PBR (`base_color`, `normal`, `metallic_roughness`, `AO`, `emissive`) (`[A3-7]`)

**Files:**
- Create: `crates/render/src/d3/models.rs`, `crates/render/src/d3/pbr_textured.wgsl`
- Modify: `crates/render/src/d3/mod.rs`, `crates/render/Cargo.toml`
- Test: `crates/render/tests/d3_glb_pbr_capture.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Mesh3dId { pack, index }`, `ModelAsset3d::decode_l3d`, `DrawItem3d::Mesh`, `MaterialAsset3d`, `UvTransform3d`
- Produces:
  - Lazy `ModelPack` decoding and GPU mesh/texture caching inside `Renderer3d` keyed by `(pack.blobs.as_ptr(), index)` (mirroring `SpriteRenderer`'s lazy `Atlas` upload so `GameRunner`, `web::Player`, `Screenshots`, `Capturer`, and `linterna mcp` render `.glb`/`.l3d` models automatically with zero runner changes)
  - `pub const PBR_TEXTURED_WGSL: &str` passing `render::shader::portable_violations` (WebGL2 GLSL ES 3.00 compliant)
- Gate flag: `--allow-protected-edits crates/render/Cargo.toml` (add `assets3d` as an optional dependency and `d3 = ["render_core/d3", "dep:assets3d"]`, so a 2D build never compiles it)

- [ ] **Step 1: Write failing test `crates/render/tests/d3_glb_pbr_capture.rs` and append `mod d3_glb_pbr_capture` to `crates/render/tests/suite/main.rs`**

Start the file with `#![cfg(feature = "d3")]`.

Include `pbr_normal_map_and_uv_transform_match_gltf_plus_y_convention` plus emissive/AO/roughness channel response assertions on an imported `.glb` fixture.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 --test render_tests -- d3_glb_pbr_capture::`, expect FAIL**
- [ ] **Step 3: Implement `d3/models.rs` and `d3/pbr_textured.wgsl`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --features d3 && cargo clippy -p render --features d3 --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-7] Render imported .glb/.l3d meshes with portable textured PBR and normal maps`**

---

### Task 9: Wire `Scene3d` `.glb` Model Nodes, Sockets, and Sample Showcase (`[A3-8]`)

**Files:**
- Modify: `crates/scene3d/Cargo.toml`, `crates/scene3d/src/emit.rs`, `crates/samples/Cargo.toml`, `crates/samples/src/arena_3d.rs`
- Test: `crates/samples/tests/arena_3d_glb_models.rs`, `crates/samples/tests/suite/main.rs`

**Interfaces:**
- Consumes: `assets3d::ModelAsset3d`, `Scene3d`, `Socket3d`, `EquipmentSet3d`
- Produces:
  - `Scene3d::bind_models(&mut self, models: &[ModelAsset3d])` populating node `Socket3d` children, `EquipmentSet3d` group masks, and `SpatialWorld3d` extracted `.glb` colliders (`*-col` / `*-convex`)
  - Textured `.glb` prop fixture rendered inside `samples::arena_3d`
- Gate flags: `--allow-protected-edits crates/scene3d/Cargo.toml --allow-protected-edits crates/samples/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/samples/tests/arena_3d_glb_models.rs` and append `mod arena_3d_glb_models` to `crates/samples/tests/suite/main.rs`**

Assert a `.scene3d.json` node referencing a packed `.glb` prop attaches a child prop to its `Socket3d` landmark, registers its `*-col` bounds in `SpatialWorld3d`, passes `spatial_check` (`grounding` + `intersections`), and renders textured pixels in `Capturer`.

- [ ] **Step 2: Run test, expect FAIL**
- [ ] **Step 3: Implement `Scene3d::bind_models` and add the packed `.glb` prop to `Arena3d`**
- [ ] **Step 4: Run full Track 4 verification**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p assets3d -p devtools -p scene3d -p render -p samples --features d3 && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check`
Expected: PASS.

- [ ] **Step 5: Commit `[A3-8] Integrate .glb models, Arcilla sockets, and colliders into Scene3d and Arena3d`**
