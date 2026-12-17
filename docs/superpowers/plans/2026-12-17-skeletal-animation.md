# Skeletal animation (SK): plan

Implements `docs/superpowers/specs/2026-12-17-skeletal-animation-contract.md` ("the contract"; "rule N" and "test N" below are its fixed rules and conformance tests). Every step follows `docs/PROCESS.md`: one branch `step/SK-<n>-<slug>` from the tip of `develop`, at most 300 changed lines of non-test source (600 for a game crate that depends on the facade), the failing test written first and seen to fail on the parent, a `## [SK-n] ...` LOG entry with the plan, the first failing test and the results, the gate on the step's commit, fast-forward on `GATE: PASS`.

## Shape

- **`fixed`** gains saturating `Fx` operations, `Affine`, `Angle::atan2`, `Angle::from_degrees_fx`, `Fx::acos_angle`, `decimal_scaled` and `Fx::from_decimal`: everything the skeleton core needs that is not specific to skeletons.
- **`skel`** (new, float-free) holds the whole runtime: the data model and `.skel.json`, timelines and curves, `AnimState`, IK, events, skinning, `Skeleton`, its drawing into `DrawItem::Mesh`, its serialization for agents, and the conformance fixtures and goldens.
- **`game`** gains `DrawItem::Mesh`; **`render`** gains the textured mesh pipeline and per-vertex interpolation. These two steps do not depend on `skel` and run in their own lane.
- **`devtools`** gains the Spine and DragonBones readers and the `skeletons` section of `assets.json`; **`scene`** gains bone following; **`linterna`**, **`samples`** and **`app`** gain the feature, the demo game and the bench.

## Milestones

| Milestone | Steps | What it proves |
| --- | --- | --- |
| M1 Math | SK-1a, SK-1b | Saturating affine transforms, atan2 and exact decimals in fixed point |
| M2 Data | SK-G, SK-2, SK-3a, SK-3b | A validated skeleton loads from our own format and gives its setup pose |
| M3 Motion | SK-4, SK-5, SK-6a, SK-6b, SK-6c, SK-7 | Timelines, curves, tracks, crossfades, layers, events and IK, all integer and drift-free |
| M4 Geometry | SK-8a, SK-8b | Skinned meshes, regions, hit boxes and points where they are drawn |
| M5 Drawing | SK-9, SK-10a, SK-10b, SK-11 | Textured meshes in the draw list and the renderer, interpolated between ticks; skeletons draw |
| M6 Integration | SK-12p, SK-12a, SK-12b, SK-13, SK-16 | Agents read bones, saves and netplay work, the demo is registered, scene nodes follow bones |
| M7 Import | SK-14a, SK-14b, SK-14c, SK-15, SK-18a, SK-18b | Spine and DragonBones exports build into games through `cargo xtask assets` |
| M8 Proof | SK-17 | The bench's figures, the browser check and the guide |

Total: 18 step numbers plus SK-G; with the parts, 30 gated steps.

## New dependencies and gate changes

- **No new crate.** Everything is `fixed`, `game`, `serde`, `serde_json` and `thiserror`; `proptest` is dev-only, as elsewhere. `devtools` needs `serde_json`'s `raw_value` feature (already used by `world`) and `proptest` as a dev-dependency.
- **SK-G** adds `skel` to `FLOAT_FREE_CRATES` in `xtask/src/gate/checks/static_checks.rs` before the crate exists (a name with no crate matches nothing), so every `skel` step is checked float-free from its first line. It is a tightening, so the reviewer sets `GATE_EPOCH` to SK-G's merged commit in a one-line follow-up commit right after the merge, as RN-7's was, and runs the canary gate (owner rule on gate changes) before SK-2 is gated.
- **Game change.** SK-12p adds `SaveGame::prepare` with a default body, so no existing game changes.
- **New workspace member.** SK-2 needs `--allow-new-member skel`. Like `netplay`, `skel` starts without a merged test harness, because the gate refuses harness keys in a new member's manifest.
- **Protected manifest edits.** Every step that changes an existing manifest needs the reviewer's `--allow-protected-edits <path>`, one flag per path: `crates/skel/Cargo.toml` in SK-11 (`render` dev-dependency) and SK-12b (`netplay` dev-dependency), `crates/scene/Cargo.toml` and `crates/linterna/Cargo.toml` in SK-16, `crates/devtools/Cargo.toml` in SK-14a, `crates/linterna/Cargo.toml`, `crates/samples/Cargo.toml` and `crates/app/Cargo.toml` in SK-13. Each step's LOG entry lists its flags.
- **Features in the gate.** The gate's test run uses default features, so `linterna`'s `skel` feature is default-on (rule 28), and `samples` turns it on explicitly because it uses the facade with defaults off.
- **Generated code counts.** The size check counts every changed `.rs` line, generated or not, and has no override. So fixtures are `.skel.json` data (not counted), `skel_demo`'s skeleton stays small, and SK-15 keeps generated `skeletons.rs` to a few lines per skeleton plus one constant per name.

## Parallel lanes

```
Lane M (math)        SK-1a -> SK-1b
Lane G (gate)        SK-G (any time before SK-2)
Lane K (core)        after SK-1b and SK-G: SK-2 -> SK-3a -> SK-3b -> SK-4 -> SK-5 -> SK-6a -> SK-6b -> SK-6c -> SK-7 -> SK-8a -> SK-8b
Lane R (render)      SK-9 -> SK-10a -> SK-10b            (any time; needs nothing from skel)
Lane D (draw)        after SK-8b and SK-10b: SK-11
Lane I (integration) SK-12p any time ;  after SK-11: SK-12a ;  after SK-12a and SK-12p: SK-12b -> SK-13 -> SK-16
Lane P (import)      after SK-3b: SK-14a -> SK-14b ;  after SK-14b and SK-12b: SK-14c ;  after SK-14c and SK-13: SK-15 ;  after SK-14c and SK-15: SK-18a -> SK-18b
Lane S (proof)       after SK-13 and SK-15: SK-17
```

Steps in different lanes touch different crates or files, so they can run in separate worktrees at once; within a lane each step starts from the merged tip of the step before it (PROCESS 6.1 item 4). The render lane and the gate lane can start on day one. The import lane starts as soon as the format exists (SK-3b), because the readers only write `.skel.json`; the pose goldens of imported fixtures need evaluation, so they come in SK-14c and SK-18b. SK-13, SK-15 and SK-17 all touch `crates/samples` or `crates/app` and run in that order.

## Steps

Each step lists: goal; files; the first failing test (new test files, so red on the parent by missing items unless stated); done when; depends on.

**Size.** The gate refuses a step over 300 changed lines of engine source (`.rs` and `.wgsl` outside the test directories, generated files included). Every step here is sized to fit; an implementer who finds one will not fit splits it into lettered parts, each with its own failing test and LOG entry, before writing it, and never compresses code to squeeze under the limit. Existing test files are immutable: every step adds new test files.

### M1 Math

**SK-1a Saturating arithmetic, `Affine` and exact decimals.**
- Goal: `Fx::add_sat`, `sub_sat`, `mul_sat`, `div_sat` and their counted forms with `Sat` (rule 7); `decimal_scaled`, `decimal_product_scaled` and `Fx::from_decimal` (rule 3); `Affine` with `from_parts` (rule 6's local order, taking `Angle`s), `then`, `apply`, `apply_vector` and `inverse`, all saturating.
- Files: `crates/fixed/src/sat.rs`, `crates/fixed/src/affine.rs`, `crates/fixed/src/decimal.rs` (new), `crates/fixed/src/lib.rs`.
- First failing test: `crates/fixed/tests/affine.rs` (test 1 without `rotation` and `scale`), `crates/fixed/tests/decimals.rs` (test 3).
- Done: tests pass; `fixed` stays float-free.
- Depends on: nothing.

**SK-1b `atan2`, `acos_angle`, degrees and the affine's parts.**
- Goal: integer CORDIC `Angle::atan2` (i64, 32 iterations, the arctangent table as integer constants in the source with a comment giving how they were computed), `Fx::acos_angle`, `Angle::from_degrees_fx` and `to_degrees_fx`, `Affine::rotation` and `Affine::scale` (a reflection's sign on y, tested by recomposition).
- Files: `crates/fixed/src/atan.rs` (new), `crates/fixed/src/affine.rs`, `crates/fixed/src/angle.rs`.
- First failing test: `crates/fixed/tests/atan2.rs` (test 2, with its exact-angle table as `crates/fixed/tests/data/atan2.csv`, generated offline by a script described in the LOG entry and not committed as code), and `crates/fixed/tests/affine_parts.rs` (the rest of test 1).
- Done: tests pass.
- Depends on: SK-1a.

### M2 Data

**SK-G `skel` is float-free.**
- Goal: add `skel` to `FLOAT_FREE_CRATES` (8 entries, or 9 if DG-G merged first); the reviewer's `GATE_EPOCH` follow-up and canary.
- Files: `xtask/src/gate/checks/static_checks.rs`.
- First failing test: `xtask/tests/gate_skel_is_float_free.rs`: a scratch workspace member named `skel` with an `f32` in its source is refused by the static check.
- Done: test passes; canary passes.
- Depends on: nothing.

**SK-2 The `skel` crate: data model and setup pose.**
- Goal: the seam's data types and typed ids, `SkelError`, rule 6's inherit formulas and world transforms of the unflipped setup pose (flips per rule 18 come with the full pose in SK-6a), saturation counting with `Sat`; the crate skeleton (`forbid(unsafe_code)`, `[lints] workspace = true`); `skel::conformance` with the `chain` fixture built in test code (no data format yet).
- Files: `crates/skel/Cargo.toml` (with `fixed`, `game`, `serde`, `serde_json`, `thiserror`, and `proptest` as a dev-dependency from the start, so SK-3b needs no protected edit), `src/lib.rs`, `src/data.rs`, `src/ids.rs`, `src/error.rs`, `src/setup.rs`, `src/conformance/mod.rs`; root `Cargo.toml` members.
- First failing test: `crates/skel/tests/setup_pose.rs` (test 4).
- Done: test passes; `--allow-new-member skel`.
- Depends on: SK-1b, SK-G.

**SK-3a `.skel.json`: read, write, fingerprint.**
- Goal: rule 2's format with serde (unknown fields refused), canonical `to_json`, rule 4's fingerprint, `bind`; `docs/skeleton-format.md`; the four fixtures as `.skel.json` data under `crates/skel/src/conformance/data/`, loaded by `skel::conformance` with `include_str!`.
- Files: `crates/skel/src/format.rs` (new), `crates/skel/src/conformance/mod.rs`, fixture data, `docs/skeleton-format.md`.
- First failing test: `crates/skel/tests/format.rs` (test 5).
- Done: test passes; the format document lists every field with its unit.
- Depends on: SK-2.

**SK-3b Validation.**
- Goal: every refusal of rule 5 with its limits and item names, and the `known_sprite` check.
- Files: `crates/skel/src/validate.rs` (new), `crates/skel/src/format.rs`.
- First failing test: `crates/skel/tests/validate.rs` (test 6).
- Done: test passes.
- Depends on: SK-3a.

### M3 Motion

**SK-4 Curves and bone channels.**
- Goal: rule 8's curves with the load-time Bezier bake and monotonic repair, and rule 10's bone channels applied with Replace at weight 1; `Animation::apply` for bone channels.
- Files: `crates/skel/src/curve.rs` (new), `crates/skel/src/timeline.rs` (new), `crates/skel/src/format.rs` (curve fields).
- First failing test: `crates/skel/tests/curves.rs` (test 7) and `crates/skel/tests/bone_channels.rs` (test 8's bone parts).
- Done: tests pass.
- Depends on: SK-3b.

**SK-5 Slot, deform, draw-order and IK channels; skins.**
- Goal: rule 10's colour, attachment, deform, draw-order, IK mix and bend channels; skins and the skin set (rule 9).
- Files: `crates/skel/src/timeline.rs`, `crates/skel/src/skin.rs` (new).
- First failing test: `crates/skel/tests/slot_channels.rs` (test 8's other parts).
- Done: test passes.
- Depends on: SK-4.

**SK-6a `Skeleton`, `AnimState` and the playhead.**
- Goal: `Skeleton::new`, `set` and `queue` without mixes, the closed-form playhead and completion (rule 12), promotion ticks (rule 13 without mixes), `update` and `advance` without events, `pose()` with tracks and Replace at the entry weight (rule 15 without IK and deforms).
- Files: `crates/skel/src/skeleton.rs` (new), `crates/skel/src/state.rs` (new), `crates/skel/src/pose.rs` (new).
- First failing test: `crates/skel/tests/playhead.rs` (test 9 and test 10 for unmixed scripts without events).
- Done: tests pass.
- Depends on: SK-5.

**SK-6b Mixing and layers.**
- Goal: rule 13's mixes and `clear`, rule 14's per-channel mix, Add for each channel kind, and the attachment and draw-order share rule.
- Files: `crates/skel/src/state.rs`, `crates/skel/src/pose.rs`, `crates/skel/src/blend.rs` (new).
- First failing test: `crates/skel/tests/mixing.rs` (test 11, the mixed scripts of test 10 without events).
- Done: tests pass.
- Depends on: SK-6a.

**SK-6c Events.**
- Goal: rule 16: which tick each key, `skel.complete` and `skel.loop` belongs to, mixing-out shares, the sort key, `ctx.emit` with `&'static` names, `FiredEvent`s.
- Files: `crates/skel/src/events.rs` (new), `crates/skel/src/skeleton.rs`.
- First failing test: `crates/skel/tests/events.rs` (test 12 and the event half of test 10).
- Done: tests pass.
- Depends on: SK-6b.

**SK-7 IK.**
- Goal: rule 17's one- and two-bone IK in the grandparent's space, game targets, mix and bend, and its place in rule 15's order.
- Files: `crates/skel/src/ik.rs` (new), `crates/skel/src/pose.rs`.
- First failing test: `crates/skel/tests/ik.rs` (test 13).
- Done: test passes.
- Depends on: SK-6c.

### M4 Geometry

**SK-8a Skinning and geometry.**
- Goal: rule 18's deforms, plain and weighted skinning, regions as quads, colours, `Geometry`.
- Files: `crates/skel/src/geometry.rs` (new), `crates/skel/src/pose.rs`.
- First failing test: `crates/skel/tests/skinning.rs` (test 14).
- Done: test passes.
- Depends on: SK-7.

**SK-8b Bounds, points and purity.**
- Goal: rule 19's `bounds`, `contains` and `point`, and the purity proptest.
- Files: `crates/skel/src/query.rs` (new).
- First failing test: `crates/skel/tests/queries.rs` (tests 15, 16).
- Done: tests pass.
- Depends on: SK-8a.

### M5 Drawing

**SK-9 `DrawItem::Mesh`.**
- Goal: the new variant and `game::mesh_is_drawable` (rule 20's validation), its `DrawList` bookkeeping, and an arm in every exhaustive `match` over `DrawItem` (known: `crates/render/src/capture.rs`, `crates/render/src/plan/select.rs`, the frame builders; the rest found by `cargo check --workspace` and listed in the LOG). The renderer draws nothing for it until SK-10a, a documented one-step gap.
- Files: `crates/game/src/draw.rs`, the matching files above.
- First failing test: `crates/game/tests/draw_mesh.rs` (the validation half of test 17).
- Done: test passes; every existing golden unchanged (rule 23).
- Depends on: nothing.

**SK-10a The textured mesh pipeline.**
- Goal: `TexturedVertex` with the atlas page, `shaders/mesh_textured.wgsl` sampling the atlas array (the existing atlas bind group), batching with sprites and fills by layer (rule 20), both spaces.
- Files: `crates/render/src/mesh_textured.rs` (new), `crates/render/src/shaders/mesh_textured.wgsl` (new), `crates/render/src/frame.rs`, `crates/render/src/pipeline.rs`.
- First failing test: `crates/render/tests/mesh_textured.rs` (test 18 and the layering half of test 17).
- Done: tests pass on lavapipe in the gate.
- Depends on: SK-9.

**SK-10b Mesh interpolation.**
- Goal: rule 21's per-vertex interpolation and `render::interpolated_mesh_points`.
- Files: `crates/render/src/draw_list.rs`, `crates/render/src/mesh_textured.rs`, `crates/render/src/lib.rs`.
- First failing test: `crates/render/tests/mesh_interpolation.rs` (test 19).
- Done: test passes.
- Depends on: SK-10a.

**SK-11 Skeletons draw.**
- Goal: `Skeleton::draw` (with `space` and `snap`) and `draw_bones` (rules 18, 21).
- Files: `crates/skel/src/draw.rs` (new), `crates/skel/Cargo.toml` (`render` dev-dependency for the golden capture).
- First failing test: `crates/skel/tests/draw.rs` (test 20; golden committed as data).
- Done: test passes.
- Depends on: SK-8b, SK-10b.

### M6 Integration

**SK-12p `SaveGame::prepare`.** (Its test uses its own game type and flag, and test 21 uses skeleton names no other test registers, because the registry and the flag are process-wide and tests run in parallel threads.)
- Goal: rule 26's save hook: `SaveGame::prepare()` with a default no-op body, called first in `SaveFile::of` and `SaveFile::into_session`.
- Files: `crates/game/src/save.rs`.
- First failing test: `crates/game/tests/save_prepare.rs`: a scratch `SaveGame` whose `prepare` sets a flag that its state's `Deserialize` requires loads through `into_session` and refuses without the call; existing save tests unchanged.
- Done: test passes.
- Depends on: nothing.

**SK-12a Serde, the registry and hashing.**
- Goal: rule 26's serialized shape with derived bones, `Deserialize` through `register` and `lookup` keyed by (name, fingerprint) with the binding in the fingerprint (rule 4), `SkeletonId::leak` and its name-and-fingerprint equality, rule 27's `HashState`.
- Files: `crates/skel/src/serde.rs` (new), `crates/skel/src/registry.rs` (new), `crates/skel/src/hash.rs` (new).
- First failing test: `crates/skel/tests/serde_hash.rs` (test 22 and the round-trip and refusal half of test 21, on fixtures without a game).
- Done: tests pass.
- Depends on: SK-11.

**SK-12b `Puppet`, replay queries, the sync test and goldens.**
- Goal: `skel::conformance::Puppet` (a minimal `Game` with `Config = ()` holding one fixture skeleton, scripted by inputs, implementing `SaveGame` with `prepare`), the replay-query and save halves of test 21, test 23 through `netplay::sync_test`, and test 24's pose goldens with the golden runner in `conformance/goldens.rs`, which the importer steps reuse.
- Files: `crates/skel/src/conformance/puppet.rs` (new), `crates/skel/src/conformance/goldens.rs` (new), golden data, `crates/skel/Cargo.toml` (`netplay` dev-dependency).
- First failing test: `crates/skel/tests/puppet.rs` (the rest of test 21, tests 23 and 24).
- Done: tests pass.
- Depends on: SK-12a, SK-12p.

**SK-13 Facade and the demo.**
- Goal: the `skel` feature (default on), `linterna::skel`, prelude entries (rule 28); `samples::skel_demo` on the `layered` fixture, with `crates/samples/Cargo.toml` turning on `linterna/skel`; its registration as a preview in `crates/app/src/registry.rs`.
- Files: `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`, `crates/samples/Cargo.toml`, `crates/samples/src/skel_demo.rs` (new), `crates/samples/src/lib.rs`, `crates/app/src/registry.rs`, `crates/app/Cargo.toml` if needed.
- First failing test: `crates/app/tests/skel_demo_agent.rs` (test 26).
- Done: test passes; `cargo check -p linterna --no-default-features` still builds (PROCESS 6.1 item 9).
- Depends on: SK-12b.

**SK-16 Scene follows bones.**
- Goal: rule 25's `Scene::follow_bone` with the documented decomposition, behind `scene`'s optional `skel` feature, which `linterna/skel` enables (so the step also edits `crates/linterna/Cargo.toml`, protected).
- Files: `crates/scene/src/follow.rs` (new), `crates/scene/src/lib.rs`, `crates/scene/Cargo.toml`.
- First failing test: `crates/linterna/tests/skel_follow_bone.rs` (test 25; in `linterna`'s tests, where the default `skel` feature turns `scene/skel` on, so the new test file needs no `cfg`).
- Done: test passes.
- Depends on: SK-13 (which creates `linterna/skel`, the feature that turns `scene/skel` on).

### M7 Import

Owner decision 2 settles the fixture exports: free tools where they run headlessly, otherwise hand-written files labeled as such; the tool and version that made each (or "hand-written") is recorded in the LOG.

**SK-14a The Spine JSON reader: bones, slots and skins.**
- Goal: `devtools::skel_import::spine` reading the skeleton header, bones (both inherit keys, refusing `noScaleOrReflection`), slots, skins with region, point and bounding-box attachments, events and IK definitions, exactly (rule 3), refusing unsupported features with names (rule 31), writing `.skel.json` validated through `from_json`. Written from the public format page and the fixture exports only; the LOG entry states that no runtime source was consulted (decision 4).
- Files: `crates/devtools/src/skel_import/mod.rs` (new), `crates/devtools/src/skel_import/spine.rs` (new), `crates/devtools/src/lib.rs` (the `skel_import` module line), `crates/devtools/Cargo.toml` (`skel`, `serde_json/raw_value`, `proptest` dev-dependency).
- First failing test: `crates/devtools/tests/spine_import.rs` (test 27's Spine setup data, test 28's Spine cases for setup features).
- Done: tests pass.
- Depends on: SK-3b.

**SK-14b The Spine JSON reader: meshes.**
- Goal: plain and weighted mesh attachments, uvs (rule 3's 65535 scale), weights with the residue rule, hulls, and their refusals (linked meshes, sequences).
- Files: `crates/devtools/src/skel_import/spine_mesh.rs` (new), `crates/devtools/src/skel_import/spine.rs`, `crates/devtools/src/skel_import/mod.rs`.
- First failing test: `crates/devtools/tests/spine_import_mesh.rs`.
- Done: test passes.
- Depends on: SK-14a.

**SK-14c The Spine JSON reader: animations.**
- Goal: every channel of rule 10 split from Spine 4.x's combined timelines, per-channel Bezier control values, events with values, draw order, deform; the fuzz half of rule 32; pose goldens of the imported fixtures through SK-12b's golden runner.
- Files: `crates/devtools/src/skel_import/spine_anim.rs` (new), `crates/devtools/src/skel_import/spine.rs`, `crates/devtools/src/skel_import/mod.rs`.
- First failing test: `crates/devtools/tests/spine_import_anim.rs` (the rest of test 27's Spine half, test 29 for Spine).
- Done: tests pass.
- Depends on: SK-14b, SK-12b (IK, skinning and events from SK-7 to SK-8b come with it).

**SK-15 Skeletons in `assets.json`.**
- Goal: rule 29: the `skeletons` section with its `"path"` and `"spine"` keys (the `"dragonbones"` key is wired by SK-18b), import at build time, image packing from the `images` folder, validation against the packed names, generated `skeletons.rs` (`LazyLock<SkeletonId>`, `register()`, constants), `--check`; `skel_demo` switches to an imported fixture.
- Files: `crates/devtools/src/assets.rs`, `crates/devtools/src/skel_assets.rs` (new), `crates/samples/assets.json`, the regenerated `crates/samples/src/sprites.rs` and new `skeletons.rs` (counted; the LOG states their line counts).
- First failing test: `crates/devtools/tests/skel_assets.rs` (test 30).
- Done: test passes; `cargo xtask assets --check` clean.
- Depends on: SK-14c, SK-13.

**SK-18a The DragonBones reader: setup data.**
- Goal: `devtools::skel_import::dragonbones` for format 5.5: armature, bones, slots, skins, image and mesh displays, IK, events, with the y-down conversion; refusals.
- Files: `crates/devtools/src/skel_import/dragonbones.rs` (new), `crates/devtools/src/skel_import/mod.rs`, fixture exports.
- First failing test: `crates/devtools/tests/dragonbones_import.rs`.
- Done: test passes.
- Depends on: SK-14c, SK-15.

**SK-18b The DragonBones reader: animations.**
- Goal: DragonBones frames, tweens and curves mapped onto rule 8's curves and rule 10's channels; pose goldens of the imported fixtures; fuzzing; the `"dragonbones"` key in `assets.json`'s `skeletons` section.
- Files: `crates/devtools/src/skel_import/dragonbones_anim.rs` (new), `crates/devtools/src/skel_import/mod.rs`, `crates/devtools/src/skel_assets.rs`.
- First failing test: `crates/devtools/tests/dragonbones_import_anim.rs` (test 27's DragonBones half, test 29 for DragonBones).
- Done: tests pass.
- Depends on: SK-18a.

### M8 Proof

**SK-17 The bench, the browser check and the guide.**
- Goal: `linterna skel-bench` (rule 33's figures, saturations) as a subcommand in `crates/app/src/cli.rs`; a "Skeletal animation" section in `docs/GUIDE.md` (import, play, layer, IK, events, reading bones in `tick`, saves and `register()`, the chord note of decision 10); the LOG records the bench's first figures from the Hetzner box and this Mac, and a manual check that `skel_demo`'s pose goldens match in the web build (rule 30).
- Files: `crates/app/src/cli.rs`, `crates/app/src/skel_bench.rs` (new), `docs/GUIDE.md`.
- First failing test: `crates/app/tests/skel_bench_runs.rs` (the bench runs for 10 iterations and prints every figure's name).
- Done: test passes; figures in the LOG.
- Depends on: SK-13, SK-15.

### Later (not in this plan's count)

- Transform and path constraints, clipping, linked meshes and blend modes, each when a game needs it (decision 7).
- A skeleton viewer as an on-demand agent-built tool (decision 9).
- Materials on meshes (render targets and shaders contract follow-up).
- Pose caching across draws for crowds of identical characters, if the bench shows a need.

## Risks

- **Fixed-point precision on large skeletons.** Spine skeletons are authored in pixels, often several hundred tall; the importer's `scale` brings them to world units, and rule 7's saturation counter shows any overflow. The bench and test 16 watch it.
- **Format drift.** Spine's JSON gains fields between versions and its documentation lags; the readers refuse what they do not know that changes the pose and skip what does not, and every refusal names the field, so a new export fails loudly rather than drawing wrong.
- **Licensing.** Decision 4 rests on Esoteric's license text and public staff statements; the owner decided that no written confirmation is needed, since the reader is independent and copies no runtime code.
- **Renderer cost.** One draw item per slot means hundreds of items per crowd; the textured pipeline batches by layer like sprites, and the bench measures it.

## Review rounds

1. **Round 1: rejected** (4 blockers, 15 majors, 15 minors). Fixed: the event cap broke update-once equivalence, so events now belong to computed ticks with no cap and a full sort key, and a key at 0 fires (rule 16); the seam no longer puts serde on `fixed` types, and `Skeleton` has one serialized shape for agents and saves with a name registry for deserializing, since `SaveGame` needs `DeserializeOwned` (rule 26); SK-2 depends on SK-1b; the crate's own tests use a `Puppet` game inside `skel`, and `samples` turns on `linterna/skel` explicitly (rule 28, SK-12b, SK-13); goldens claim Linux gate and macOS runs only, with the browser checked by hand (rule 30); rule 13 fixes every start, promotion and mix tick and drops `now` parameters; crossfades mix per channel before applying once (rule 14); timelines are single-channel with per-channel absolute Bezier samples (rules 8, 10); `decimal_scaled` converts seconds and uvs exactly (rule 3); `from_json` validates names without an atlas and `bind` resolves them (rule 29); inherit modes have formulas and `noScaleOrReflection` is refused (rule 6); flips are a root reflection that every pose value shares, and IK solves in the grandparent's space (rules 17, 18); the vertex carries the atlas page and the renderer files that match `DrawItem` are named, with a public interpolation seam (SK-9, SK-10); `draw` takes `space` and `snap`; licensing claims are cited and softened (decision 4); oversized steps are split in advance and fixtures are data; `Fx` operators are banned in `skel` for saturating ones (rule 7). Minors: SK-G lands first with a follow-up `GATE_EPOCH` commit; `TrackPlay` avoids the prelude's `Play`; `source` field; topmost-first `contains`; IK targets may not descend from their bones; the half-share tie; `tick_rate` hashed; a tighter atan2 bound; protected edits listed; uv scale; `u16` indices explained; per-format goldens; axis conversion documented; Spine's `inherit` key; fingerprint-tagged ids.
2. **Round 2: rejected** (1 blocker, 8 majors, 9 minors). Fixed: events at an entry's start tick were never emitted because `set` starts entries at `now`, so entries carry `start_events_owed` and the next `update` emits them (rules 13, 16); `Affine::scale` puts a reflection's sign on y and tests check recomposition (seam, test 1); flips are applied after the whole pose, so `OnlyTranslation` and `NoRotation` bones mirror too, and IK solves unflipped (rules 15, 17, 18); blending lerps each entry's full result, which fixes Add mixes against `base`, mixed blend modes and `clear`, with mix fields on `Track` (rule 14); queued entries start no earlier than they were queued (`queued_at`, rule 13); `Curve::Bezier` holds its control points and derives the baked ones (rules 2, 8); imported weights give their rounding residue to the largest weight (rule 3); SK-14c depends on SK-12b's golden runner; saves load through a new `SaveGame::prepare` hook (SK-12p), the fingerprint covers the sprite binding, and `SkeletonId::leak` exists (rules 4, 26). Minors: the full event sort with absolute time, loop index and kind; `decimal_product_scaled`, and degrees not scaled; Add scale uses the key multiplier; `SkeletonId` equality by name and fingerprint; IK lengths and angles in the grandparent's space; `Puppet` uses `Config = ()`; `Angle::to_degrees_fx`; `elapsed_us` is `u64`; the `"dragonbones"` key moves to SK-18b and `devtools` module edits are listed.
3. **Round 3: rejected narrowly** (0 blockers, 4 majors, 13 minors; every round 2 fix held except the serialized shape). Fixed: rule 26 writes every `Track` and `Entry` field, so saves taken mid-mix round-trip and pass `SaveFile::of`'s read-back; saturations are counted through a `Sat` counter and counted forms in `fixed` (rule 7, SK-1a); `Skeleton::new` takes the creation tick; `Deserialize` falls back to the one registered skeleton of a name, so saves survive an edited skeleton or atlas. Minors: SK-2's goal no longer mentions root flips; the half-share split is `r < 1/2` in rules 14 and 16 and events sort by entry start tick; rule 7 also bans `Fx::add` and friends and `Vec2Fx` operators; Bezier points are clamped to the segment and zero-length segments defined; `set` after `clear`; `init` versus `prepare` wording; `scene`'s bone following is behind an optional `skel` feature so the facade feature means something; unbound attachments draw nothing; 30 steps; SK-2's manifest has its dev-dependencies from the start; test 30 calls the devtools entry point; process-wide state in tests uses unique names; `skel.loop`'s value.
4. **Round 4 (fix check): accepted with minors.** Every round 3 fix held. Fixed after it: SK-16 depends on SK-13, which creates the `linterna/skel` feature it extends, and its test lives in `linterna`'s tests so it runs with default features and needs no `cfg`; test 12 and rule 14 agree that at exactly one half the current entry owns events and swaps; `set` after `clear` restarts the mix at `now`; an entry sequence breaks sort ties between entries with one start tick; rule 7 bans every `core::ops` impl of `Fx` and `Vec2Fx`; the unbound-attachment note sits on `draw`; `scene`'s `skel` dependency is marked optional; the error section matches the name fallback. Per the owner's cap, review stops here.
