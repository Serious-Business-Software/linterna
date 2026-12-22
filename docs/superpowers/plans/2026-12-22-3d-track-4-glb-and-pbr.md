# 3D Track 4: Clean-Room `.glb` Asset Pipeline and PBR Rendering Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a zero-new-dependency, float-free `.glb` / `.l3d` asset pipeline (`crates/assets3d` + `cargo xtask assets`) and textured metallic-roughness PBR + normal/AO/emissive rendering in `crates/render`, engineered for seamless round-trip fidelity with Arcilla (`../render`).

**Architecture:** `"assets3d"` is already pre-registered in `FLOAT_FREE_CRATES` by Track 1 (`D3-G`). `crates/assets3d` validates Khronos glTF 2.0 `.glb` wire chunks, accessor bounds, and node graphs using only approved crates (`serde`, `serde_json`, `bytemuck`, `png`, `sha2`, `thiserror`), extracts simulation metadata (AABBs, collider hulls, rest-forward `+Z`->`-Z` normalized transforms, `Socket3d` landmarks, `EquipmentGroup` sets, bone bind trees) via `fixed::ieee754`, and serializes compact `.l3d` runtime blobs. `crates/devtools` adds pack-time tangent generation, >64-bone submesh partitioning, and `assets.json` `"models"` codegen; `crates/render` uploads `.l3d` meshes and PBR texture maps (`base_color`, `normal`, `metallic_roughness`, `occlusion`, `emissive` + `KHR_texture_transform`) within the WebGL2 portable shader profile.

**Tech Stack:** Safe Rust 2024 (`#![forbid(unsafe_code)]`), `fixed`, `game`, `assets3d`, `devtools`, `render` (`wgpu` 30, `naga` 30), `png`, `bytemuck`.

**Spec:** `docs/superpowers/specs/2026-12-22-25d-3d-architecture-design.md`

## Global Constraints

- Prerequisites: Tracks 1 (including `D3-G` + `GATE_EPOCH` bump), 2, and 3 merged to `develop`.
- Zero new third-party crates; `assets3d` contains zero `f32`/`f64` tokens (uses `fixed::ieee754_u32_to_fx` / `ieee754_u32_to_q30` for simulation extracts, and stores GPU vertex float words as `u32` IEEE-754 bit patterns!).
- **Arcilla `.glb` contract:** Default model rest-front when `extras.renderForward` is absent is `+Z` (Khronos glTF 2.0 Section 3.4 & Arcilla `ForwardAxis::PositiveZ`), baked once into Linterna `-Z` forward at pack/import time; support up to 256 authored morph targets per mesh (including `TANGENT` deltas); fail hard on unknown `extensionsRequired`; cleanly degrade optional `extensionsUsed` (`KHR_materials_ior`, `clearcoat`, `transmission`, `sheen`, `KHR_lights_punctual`, `TEXCOORD_1`).
- Every step changes at most **300 lines** of non-test source. No em dashes or emojis.

## Review Focus

- Malformed or hostile `.glb` inputs (truncated BIN chunk, `byteOffset + byteLength` integer overflow in `u32`/`usize`, out-of-bounds indices, cyclic node hierarchy, non-unit quaternions, `NaN` vertex positions): must fail cleanly with typed `Asset3dError` and never panic or OOM; pinned in Task 1 (`glb_validator_rejects_overflowing_accessors_cycles_and_nan_vertices`).
- Rest-forward `+Z` -> `-Z` normalization across vertices, normals, tangents (`tangent.w` handedness preserved!), `GlbLandmark` sockets, and collider children: a character authored facing `+Z` with a right-hand weapon socket at `(+0.4, 1.0, +0.2)` must face `-Z` at `QuatFx::IDENTITY` with its right-hand socket at `(-0.4, 1.0, -0.2)` (180-degree `+Y` turn, determinant `+1`, never a mirror reflection!); pinned in Task 2 (`rest_forward_normalization_rotates_without_mirroring_handedness`).
- Arcilla `.glb` files carrying `extensionsUsed: ["KHR_materials_ior", "KHR_materials_clearcoat", "KHR_lights_punctual"]`, `TEXCOORD_1`, and 24 morph targets with `TANGENT` deltas: must import cleanly without failing, whereas `extensionsRequired: ["EXT_meshopt_compression"]` fails loudly naming `"EXT_meshopt_compression"`; pinned in Task 3 (`arcilla_extensions_and_256_morph_targets_import_while_unknown_required_fails`).
- Submesh partitioning when a character skin references 90 bones: triangles straddling >64 bones must partition into `<= 64`-bone draw submeshes with remapped `JOINTS_0` (`0..64`) so every submesh draws identically without exceeding WebGL2 uniform limits; pinned in Task 5 (`skin_partitioner_splits_90_bone_mesh_into_valid_64_bone_batches`).
- `+Y`-up tangent-space normal map orientation and `KHR_texture_transform` UV scale/offset/rotation: lighting a `.glb` quad from `+X` vs `+Y` must brighten the `+R` and `+G` normal-map slopes respectively (matching Arcilla's `flip_normal_y` GLB convention); pinned in Task 7 (`pbr_normal_map_and_uv_transform_match_gltf_plus_y_convention`).

## File Structure

- Create: `crates/assets3d/Cargo.toml`, `crates/assets3d/src/lib.rs`, `crates/assets3d/src/wire.rs`, `crates/assets3d/src/schema.rs`, `crates/assets3d/src/extract.rs`, `crates/assets3d/src/material.rs`, `crates/assets3d/src/l3d.rs`
- Create: `crates/devtools/src/models3d.rs`, `crates/devtools/src/models3d_pack.rs`
- Modify: `crates/devtools/src/assets.rs`, `crates/devtools/src/lib.rs`, `crates/devtools/Cargo.toml`
- Create: `crates/render/src/d3/models.rs`, `crates/render/src/d3/pbr_textured.wgsl`
- Modify: `crates/render/src/d3/mod.rs`, `crates/render/Cargo.toml`, `crates/game/src/d3/draw.rs`

---

### Task 1: `crates/assets3d` `.glb` Wire Parser and Accessor/Graph Validator (`[A3-1]`)

**Files:**
- Create: `crates/assets3d/Cargo.toml`, `crates/assets3d/src/lib.rs`, `crates/assets3d/src/wire.rs`, `crates/assets3d/src/schema.rs`
- Test: `crates/assets3d/tests/glb_wire_and_validation.rs`

**Interfaces:**
- Consumes: `fixed::ieee754_u32_to_fx`, `serde_json`, `png`, `sha2`, `thiserror`
- Produces:
  - `pub enum Asset3dError` (wire header mismatch, chunk bounds overflow, unknown `extensionsRequired`, invalid accessor stride/offset/index, node cycle, non-finite float)
  - `pub struct ParsedGlb<'a> { pub root: GlbJsonRoot, pub bin: &'a [u8] }` and `pub fn parse_and_validate_glb(bytes: &[u8]) -> Result<ParsedGlb<'_>, Asset3dError>`
- Gate flag: `--allow-new-member assets3d`

- [ ] **Step 1: Write failing test `crates/assets3d/tests/glb_wire_and_validation.rs`**

Include `glb_validator_rejects_overflowing_accessors_cycles_and_nan_vertices` plus a minimal valid `.glb` fixture passing validation.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d`, expect FAIL**
- [ ] **Step 3: Implement `wire.rs` (12-byte GLB header `0x46546C67`, version 2, checked `usize` chunk slicing) and `schema.rs` (glTF 2.0 JSON + checked accessor/bufferView/node DAG validation)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-1] Create crates/assets3d with clean-room GLB wire and graph validator`**

---

### Task 2: Rest-Forward Normalization and Float-Free Simulation Extraction (`[A3-2]`)

**Files:**
- Create: `crates/assets3d/src/extract.rs`
- Modify: `crates/assets3d/src/lib.rs`
- Test: `crates/assets3d/tests/sim_extract_and_forward.rs`

**Interfaces:**
- Consumes: `ParsedGlb`, `fixed::{Aabb3, Affine3, Fx, QuatFx, Vec3Fx, ieee754_u32_to_fx, ieee754_u32_to_q30}`
- Produces:
  - `pub enum AuthoredForward { PosZ, NegZ, PosX, NegX }` (parsed from `extras.renderForward`, defaulting to `PosZ`)
  - `pub struct Socket3d { pub name: String, pub bone: Option<u16>, pub local_pos: Vec3Fx, pub local_rot: QuatFx }` (from Arcilla `GlbLandmark` and `socket:*` nodes)
  - `pub struct EquipmentSet3d { pub group: String, pub active_by_default: bool, pub submeshes: Vec<u16> }` (from Arcilla `GlbEquipment` / `GlbEquipmentGroup`)
  - `pub struct ExtractedCollider3d { pub name: String, pub kind: ColliderTag3d, pub aabb: Aabb3, pub hull_points: Vec<Vec3Fx> }` (from `*-col`, `*-convex`, `*-trimesh`, `*-trigger`, or `extras.linterna.collider`)
  - `pub fn extract_model_sim(glb: &ParsedGlb<'_>) -> Result<ModelSimData, Asset3dError>`

- [ ] **Step 1: Write failing test `crates/assets3d/tests/sim_extract_and_forward.rs`**

Include `rest_forward_normalization_rotates_without_mirroring_handedness` (testing default `+Z`, explicit `renderForward: "-Z"`, and `"+X"` across vertex bounds, `GlbLandmark` sockets, and `*-convex` colliders).

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d --test sim_extract_and_forward`, expect FAIL**
- [ ] **Step 3: Implement `extract.rs` using exact integer IEEE-754 decoding and integer bit-flip sign negation (`bits ^ 0x8000_0000` for non-zero IEEE-754 `x` and `z` on `+Z`->`-Z` 180-degree `+Y` rotation, keeping `tangent.w` unchanged!)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-2] Extract float-free colliders, Arcilla sockets, and -Z normalized bounds`**

---

### Task 3: Material, Texture, Morph Target, and Extension Extraction (`[A3-3]`)

**Files:**
- Create: `crates/assets3d/src/material.rs`
- Modify: `crates/assets3d/src/lib.rs`
- Test: `crates/assets3d/tests/materials_and_extensions.rs`

**Interfaces:**
- Consumes: `ParsedGlb`, `png`
- Produces:
  - `pub struct MaterialAsset3d` (`base_color: Rgba`, `metallic: u8`, `roughness: u8`, `emissive: Rgba`, `emissive_strength: Fx`, `alpha_mode: AlphaMode3d`, `double_sided: bool`, `unlit: bool`, `uv_transform: UvTransform3d`, texture indices for `base_color_tex`, `normal_tex`, `metallic_roughness_tex`, `occlusion_tex`, `emissive_tex`)
  - `pub struct MorphTargetAsset3d` (up to 256 targets per mesh, storing `name` and packed `POSITION`/`NORMAL` delta `u32` words while consuming/validating optional `TANGENT` deltas)
  - `pub struct ImportDiagnostics { pub degraded_extensions: Vec<String>, pub punctual_lights: Vec<PunctualLightAsset3d> }`

- [ ] **Step 1: Write failing test `crates/assets3d/tests/materials_and_extensions.rs`**

Include `arcilla_extensions_and_256_morph_targets_import_while_unknown_required_fails` and embedded PNG decode validation (`png::Decoder` rejecting corrupt/oversized textures > 4096x4096).

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d --test materials_and_extensions`, expect FAIL**
- [ ] **Step 3: Implement `material.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-3] Decode glTF PBR materials, PNG textures, 256 morphs, and Arcilla extensions`**

---

### Task 4: Deterministic `.l3d` Binary Runtime Format (`[A3-4]`)

**Files:**
- Create: `crates/assets3d/src/l3d.rs`
- Modify: `crates/assets3d/src/lib.rs`
- Test: `crates/assets3d/tests/l3d_roundtrip.rs`

**Interfaces:**
- Consumes: `ModelSimData`, `MaterialAsset3d`, `MorphTargetAsset3d`, packed `[u32; 12]` `Vertex3dWords`
- Produces:
  - `pub const L3D_MAGIC: [u8; 4] = *b"L3D1";`
  - `pub struct ModelAsset3d` (`fingerprint: [u8; 32]`, `sim: ModelSimData`, `submeshes: Vec<SubmeshAsset3d>`, `materials: Vec<MaterialAsset3d>`, `textures: Vec<DecodedTexture3d>`, `skins: Vec<SkinBindAsset3d>`, `clips: Vec<RawClipAsset3d>`)
  - `ModelAsset3d::{from_glb_bytes(&[u8]) -> Result<(Self, ImportDiagnostics), Asset3dError>, encode_l3d(&self) -> Vec<u8>, decode_l3d(&[u8]) -> Result<Self, Asset3dError>}`

- [ ] **Step 1: Write failing test `crates/assets3d/tests/l3d_roundtrip.rs`**

Assert `encode_l3d` is deterministic byte-for-byte, `decode_l3d` round-trips `ModelAsset3d` identically, and truncated/corrupted `.l3d` bytes fail cleanly without panicking.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d --test l3d_roundtrip`, expect FAIL**
- [ ] **Step 3: Implement `l3d.rs` little-endian chunked binary codec with SHA-256 content fingerprint**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p assets3d && cargo clippy -p assets3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-4] Add deterministic L3D1 runtime binary codec for 3D models`**

---

### Task 5: Pack-Time Tangent Generation and 64-Bone Submesh Partitioning (`[A3-5]`)

**Files:**
- Create: `crates/devtools/src/models3d.rs`
- Modify: `crates/devtools/src/lib.rs`, `crates/devtools/Cargo.toml`
- Test: `crates/devtools/tests/models3d_partition.rs`, `crates/devtools/tests/suite/main.rs`

**Interfaces:**
- Consumes: `assets3d::ModelAsset3d`
- Produces:
  - `pub fn prepare_model_for_pack(model: &mut ModelAsset3d) -> Result<(), Asset3dError>` (generates smooth/flat normals when missing, Lengyel/MikkTSpace-compatible orthonormal tangents when `normal_tex` is present and `TANGENT` is absent, and partitions any skinned submesh using `> 64` joints into `<= 64`-joint `SubmeshAsset3d` batches with `bone_palette: Vec<u16>` and remapped `JOINTS_0` indices `0..64`)
- Gate flag: `--allow-protected-edits crates/devtools/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/devtools/tests/models3d_partition.rs` and append `mod models3d_partition` to `crates/devtools/tests/suite/main.rs`**

Include `skin_partitioner_splits_90_bone_mesh_into_valid_64_bone_batches` and missing-tangent synthesis check.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p devtools --test devtools_tests -- models3d_partition::`, expect FAIL**
- [ ] **Step 3: Implement `crates/devtools/src/models3d.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p devtools && cargo clippy -p devtools --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-5] Add pack-time tangent synthesis and 64-bone skin submesh partitioning`**

---

### Task 6: `cargo xtask assets` `"models"` Manifest Packing and `models.rs` Codegen (`[A3-6]`)

**Files:**
- Create: `crates/devtools/src/models3d_pack.rs`
- Modify: `crates/devtools/src/assets.rs`, `crates/devtools/src/lib.rs`
- Test: `crates/devtools/tests/models3d_assets_pack.rs`, `crates/devtools/tests/suite/main.rs`

**Interfaces:**
- Consumes: `assets.json` optional `"models"` map (`"crate_oak": "models/crate_oak.glb"` or `{ "path": "...", "strict_extensions": false, "ignore": [...] }`)
- Produces:
  - Packed `.l3d` files and generated `src/models.rs` constants (`pub const CRATE_OAK: Mesh3dId = Mesh3dId(0);`, `pub static MODELS: ModelPack = ...;`) checked by `cargo xtask assets --check`, leaving games without `"models"` byte-identical

- [ ] **Step 1: Write failing test `crates/devtools/tests/models3d_assets_pack.rs` and append `mod models3d_assets_pack` to `crates/devtools/tests/suite/main.rs`**
- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p devtools --test devtools_tests -- models3d_assets_pack::`, expect FAIL**
- [ ] **Step 3: Implement `models3d_pack.rs` and hook into `devtools::assets`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p devtools && cargo clippy -p devtools --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-6] Pack .glb models into .l3d and generated models.rs in cargo xtask assets`**

---

### Task 7: Textured PBR (`base_color`, `normal`, `metallic_roughness`, `AO`, `emissive`) in `crates/render` (`[A3-7]`)

**Files:**
- Create: `crates/render/src/d3/models.rs`, `crates/render/src/d3/pbr_textured.wgsl`
- Modify: `crates/render/src/d3/mod.rs`, `crates/render/Cargo.toml`, `crates/game/src/d3/draw.rs`
- Test: `crates/render/tests/d3_glb_pbr_capture.rs`, `crates/render/tests/suite/main.rs`

**Interfaces:**
- Consumes: `ModelAsset3d`, `DrawItem3d::Mesh`, `MaterialAsset3d`, `UvTransform3d`
- Produces:
  - `Renderer3d::upload_models(&mut self, gpu: &Gpu, models: &[ModelAsset3d])` (uploading vertex/index buffers and sRGB `base_color`/`emissive` + linear `normal`/`metallic_roughness`/`occlusion` 2D textures with 1x1 white/flat-normal default fallbacks)
  - `pbr_textured.wgsl` passing `render::shader::portable_violations` (WebGL2 GLSL ES 3.00 compliant!)
- Gate flag: `--allow-protected-edits crates/render/Cargo.toml` (add `assets3d` dependency)

- [ ] **Step 1: Write failing test `crates/render/tests/d3_glb_pbr_capture.rs` and append `mod d3_glb_pbr_capture` to `crates/render/tests/suite/main.rs`**

Include `pbr_normal_map_and_uv_transform_match_gltf_plus_y_convention` plus emissive/AO/roughness channel response assertions on an imported `.glb` fixture.

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render --test render_tests -- d3_glb_pbr_capture::`, expect FAIL**
- [ ] **Step 3: Implement `d3/models.rs` and `d3/pbr_textured.wgsl`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p render && cargo clippy -p render --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[A3-7] Render imported .glb/.l3d meshes with portable textured PBR and normal maps`**

---

### Task 8: Wire `Scene3d` `.glb` Model Nodes, Sockets, and Sample Showcase (`[A3-8]`)

**Files:**
- Modify: `crates/scene3d/Cargo.toml`, `crates/scene3d/src/emit.rs`, `crates/samples/Cargo.toml`, `crates/samples/src/arena_3d.rs`
- Test: `crates/samples/tests/arena_3d_glb_models.rs`, `crates/samples/tests/suite/main.rs`

**Interfaces:**
- Consumes: `assets3d::ModelAsset3d`, `Scene3d`, `Socket3d`, `EquipmentSet3d`
- Produces:
  - `Scene3d::bind_models(&mut self, models: &[ModelAsset3d])` populating node `Socket3d` children, `EquipmentSet3d` submesh visibility masks, and `SpatialWorld3d` extracted `.glb` colliders (`*-col` / `*-convex`)
  - Textured `.glb` prop fixture rendered inside `samples::arena_3d`
- Gate flags: `--allow-protected-edits crates/scene3d/Cargo.toml --allow-protected-edits crates/samples/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/samples/tests/arena_3d_glb_models.rs` and append `mod arena_3d_glb_models` to `crates/samples/tests/suite/main.rs`**

Assert a `.scene3d.json` node referencing a packed `.glb` prop attaches a child prop to its `Socket3d` landmark, registers its `*-col` bounds in `SpatialWorld3d`, passes `spatial_check` (`grounding` + `intersections`), and renders textured pixels in `Capturer`.

- [ ] **Step 2: Run test, expect FAIL**
- [ ] **Step 3: Implement `Scene3d::bind_models` and add the packed `.glb` prop to `Arena3d`**
- [ ] **Step 4: Run full Track 4 verification**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p assets3d -p devtools -p scene3d -p render -p samples && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check`
Expected: PASS.

- [ ] **Step 5: Commit `[A3-8] Integrate .glb models, Arcilla sockets, and colliders into Scene3d and Arena3d`**
