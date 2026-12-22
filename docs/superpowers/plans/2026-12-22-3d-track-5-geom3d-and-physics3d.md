# 3D Track 5: Float-Free 3D Geometry and Physics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver deterministic, rollback-ready 3D collision geometry (`crates/geom3d`) and opt-in fixed-point 3D rigid-body and character-controller physics (`crates/physics3d`), verified across native, `wasm32-unknown-unknown`, and 2-player `netplay::sync_test`.

**Architecture:** `"geom3d"` and `"physics3d"` are already pre-registered in `FLOAT_FREE_CRATES` by Track 1 (`D3-G`). `crates/geom3d` owns pure fixed-point 3D intersection, GJK-EPA, SAT, static `TriMesh3` BVH, `HeightField3`, raycast, and swept shape-cast kernels with bounded iteration budgets. `crates/physics3d` mirrors `crates/physics`: land the `Physics3dBackend` trait and executable `physics3d::conformance` suite first, then implement Linterna's fixed-point sequential-impulse 3D solver, sleeping, CCD, joints, 3D kinematic character controller (slopes, stairs, ground snap, moving platforms), and `SpatialWorld3d` emission.

**Tech Stack:** Safe Rust 2024 (`#![forbid(unsafe_code)]`), `fixed`, `game`, `geom3d`, `physics3d`, `netplay` (dev-dependency), `serde`, `schemars`.

**Spec:** `docs/superpowers/specs/2026-12-22-25d-3d-architecture-design.md`

## Global Constraints

- Prerequisites: Tracks 1 (including `D3-G` + `GATE_EPOCH` bump) through 4 merged to `develop`.
- Zero floats (`no f32, no f64, no float literals`), `#![forbid(unsafe_code)]`, and bounded loop iteration caps (`GJK_MAX_ITERS = 32`, `EPA_MAX_FACES = 64`, `CAST3_STEP_BUDGET = 32`) so degenerate inputs never hang `red_green`'s 300 s parent timer (`PROCESS.md` 6.1j).
- All body/collider iteration uses `BTreeMap` / sorted `Body3dId(u64)` keys so contact solve order is 100% deterministic across checkpoints, seeks, and platforms.
- Every step changes at most **300 lines** of non-test source. No em dashes or emojis.

## Review Focus

- Internal triangle-edge ghost collisions ("edge catching") when a sphere or character capsule slides across a flat floor made of two coplanar `TriMesh3` triangles: contact normals on shared internal edges must clamp to the triangle face normal so sliding bodies never snag on seam edges; pinned in Task 3 (`trimesh3_internal_seam_does_not_snag_sliding_capsule`).
- Degenerate GJK/EPA simplex cases (zero-volume collinear hull points, concentric identical spheres at exact distance `0`, deep center-overlap): must return a deterministic separation axis (`+Y` fallback on exact zero center delta) within `GJK_MAX_ITERS` without division by zero; pinned in Task 2 (`gjk_epa_handles_concentric_overlap_and_degenerate_hulls_within_budget`).
- Fast bullet tunneling when *both* 3D dynamic bodies move toward each other with `ccd: true` (`v_a = +40 m/s`, `v_b = -40 m/s`, thickness `0.2 m` at `60 Hz`): relative swept cast must catch first time-of-impact instead of passing through; pinned in Task 10 (`ccd_catches_head_on_fast_moving_pair`).
- 3D character controller climbing `0.30 m` stair steps, riding a moving kinematic platform, blocking on a `0.60 m` wall, and sliding down a `55 deg` unwalkable slope (`max_slope = 45 deg`, `max_step = 0.35 m`): pinned in Task 12 (`character3d_climbs_stairs_rides_platforms_and_slides_steep_slopes`).
- Checkpoint save/restore mid-stack-settle and rollback `netplay::sync_test`: restoring a serialized `FixedPhysics3d` checkpoint at tick 120 must produce the exact per-tick `StateHash` through tick 300 as an uninterrupted run; pinned in Tasks 9 and 13 (`checkpoint_restore_matches_uninterrupted_stack_hashes`, `arena3d_physics_passes_netplay_sync_test`).

## File Structure

- Create: `crates/geom3d/Cargo.toml`, `crates/geom3d/src/lib.rs`, `crates/geom3d/src/shapes.rs`, `crates/geom3d/src/gjk_epa.rs`, `crates/geom3d/src/bvh.rs`, `crates/geom3d/src/heightfield.rs`, `crates/geom3d/src/cast.rs`
- Create: `crates/physics3d/Cargo.toml`, `crates/physics3d/src/lib.rs`, `crates/physics3d/src/types.rs`, `crates/physics3d/src/backend.rs`, `crates/physics3d/src/conformance.rs`, `crates/physics3d/src/world.rs`, `crates/physics3d/src/solver.rs`, `crates/physics3d/src/sleep_queries.rs`, `crates/physics3d/src/ccd.rs`, `crates/physics3d/src/joints.rs`, `crates/physics3d/src/character.rs`, `crates/physics3d/src/spatial.rs`
- Modify: `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs` (add `physics3d` feature)
- Modify: `crates/samples/src/arena_3d.rs`

---

### Task 1: `crates/geom3d` Convex 3D Shapes and Analytic Primitive Contacts (`[P3-1]`)

**Files:**
- Create: `crates/geom3d/Cargo.toml`, `crates/geom3d/src/lib.rs`, `crates/geom3d/src/shapes.rs`
- Test: `crates/geom3d/tests/analytic_contacts.rs`

**Interfaces:**
- Consumes: `fixed::{Aabb3, Affine3, Fx, QuatFx, Vec3Fx}`
- Produces:
  - `pub enum Convex3 { Sphere { radius: Fx }, Box3 { half_extents: Vec3Fx }, CapsuleY { half_height: Fx, radius: Fx }, Hull { points: Vec<Vec3Fx> } }` (`support_point(&self, local_dir_q30: [i32; 3]) -> Vec3Fx`, `local_aabb(&self) -> Aabb3`)
  - `pub struct Contact3 { pub normal: Vec3Fx, pub depth: Fx, pub point_a: Vec3Fx, pub point_b: Vec3Fx }`
  - `pub fn sphere_vs_sphere`, `pub fn sphere_vs_obb`, `pub fn capsule_vs_sphere`, `pub fn obb_vs_obb_sat`
- Gate flag: `--allow-new-member geom3d`

- [ ] **Step 1: Write failing test `crates/geom3d/tests/analytic_contacts.rs`**

```rust
use fixed::{Fx, QuatFx, Vec3Fx};
use geom3d::{Convex3, obb_vs_obb_sat, sphere_vs_obb};

#[test]
fn sphere_and_rotated_obb_contacts_report_exact_penetration() {
    let c = sphere_vs_obb(
        Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO),
        Fx::ratio(3, 4),
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::splat(Fx::ratio(3, 2)),
    )
    .expect("touching penetration 0.25");
    assert_eq!(c.depth, Fx::ratio(1, 4));
    assert_eq!(c.normal, Vec3Fx::X);
    let _ = Convex3::Box3 { half_extents: Vec3Fx::ONE };
    assert!(obb_vs_obb_sat(Vec3Fx::ZERO, QuatFx::IDENTITY, Vec3Fx::ONE, Vec3Fx::new(Fx::from_int(3), Fx::ZERO, Fx::ZERO), QuatFx::IDENTITY, Vec3Fx::ONE).is_none());
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d`, expect FAIL**
- [ ] **Step 3: Implement `crates/geom3d/src/{lib,shapes}.rs` (`#![forbid(unsafe_code)]`, `[lints] workspace = true`)**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d && cargo clippy -p geom3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-1] Create crates/geom3d with Convex3 shapes and analytic/SAT contacts`**

---

### Task 2: Bounded Fixed-Point GJK-EPA for Arbitrary `Convex3` Pairs (`[P3-2]`)

**Files:**
- Create: `crates/geom3d/src/gjk_epa.rs`
- Modify: `crates/geom3d/src/lib.rs`
- Test: `crates/geom3d/tests/gjk_epa.rs`

**Interfaces:**
- Consumes: `Convex3`, `Contact3`, `QuatFx`, `Vec3Fx`
- Produces:
  - `pub const GJK_MAX_ITERS: usize = 32;`, `pub const EPA_MAX_FACES: usize = 64;`
  - `pub fn contact_convex3(a: &Convex3, pos_a: Vec3Fx, rot_a: QuatFx, b: &Convex3, pos_b: Vec3Fx, rot_b: QuatFx) -> Option<Contact3>`

- [ ] **Step 1: Write failing test `crates/geom3d/tests/gjk_epa.rs`**

```rust
use fixed::{Fx, QuatFx, Vec3Fx};
use geom3d::{Convex3, contact_convex3};

#[test]
fn gjk_epa_handles_concentric_overlap_and_degenerate_hulls_within_budget() {
    let s = Convex3::Sphere { radius: Fx::ONE };
    let c = contact_convex3(&s, Vec3Fx::ZERO, QuatFx::IDENTITY, &s, Vec3Fx::ZERO, QuatFx::IDENTITY)
        .expect("concentric spheres must separate");
    assert_eq!(c.depth, Fx::from_int(2));
    assert_eq!(c.normal.length(), Fx::ONE);

    let pyramid = Convex3::Hull {
        points: vec![
            Vec3Fx::new(Fx::from_int(-1), Fx::ZERO, Fx::from_int(-1)),
            Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::from_int(-1)),
            Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(1)),
            Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
        ],
    };
    let hit = contact_convex3(&pyramid, Vec3Fx::ZERO, QuatFx::IDENTITY, &s, Vec3Fx::new(Fx::ZERO, Fx::from_int(-1) + Fx::ratio(1, 4), Fx::ZERO), QuatFx::IDENTITY);
    assert!(hit.is_some());
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d --test gjk_epa`, expect FAIL**
- [ ] **Step 3: Implement `gjk_epa.rs` using `i128` Minkowski difference dot products and analytic dispatch for sphere/OBB fast paths**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d && cargo clippy -p geom3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-2] Add bounded fixed-point 3D GJK-EPA convex contact kernel`**

---

### Task 3: Static `TriMesh3` BVH and Internal-Edge Normal Smoothing (`[P3-3a]`)

**Files:**
- Create: `crates/geom3d/src/bvh.rs`
- Modify: `crates/geom3d/src/lib.rs`
- Test: `crates/geom3d/tests/trimesh_bvh.rs`

**Interfaces:**
- Consumes: `Aabb3`, `Ray3`, `RayHit3`, `Convex3`, `Contact3`
- Produces:
  - `pub struct TriMesh3` (`build(vertices: Vec<Vec3Fx>, triangles: Vec<[u32; 3]>) -> Result<TriMesh3, Geom3dError>`, `raycast(Ray3) -> Option<(u32, RayHit3)>`, `contacts_convex(&self, &Convex3, Vec3Fx, QuatFx, &mut Vec<Contact3>)`, `<= 240` lines)

- [ ] **Step 1: Write failing test `crates/geom3d/tests/trimesh_bvh.rs`**

```rust
use fixed::{Fx, QuatFx, Vec3Fx};
use geom3d::{Convex3, TriMesh3};

#[test]
fn trimesh3_internal_seam_does_not_snag_sliding_capsule() {
    let floor = TriMesh3::build(
        vec![
            Vec3Fx::new(Fx::from_int(-4), Fx::ZERO, Fx::from_int(-4)),
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::from_int(-4)),
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::from_int(4)),
            Vec3Fx::new(Fx::from_int(-4), Fx::ZERO, Fx::from_int(4)),
        ],
        vec![[0, 2, 1], [0, 3, 2]],
    )
    .unwrap();
    let cap = Convex3::CapsuleY { half_height: Fx::ratio(1, 2), radius: Fx::ratio(1, 2) };
    let mut contacts = Vec::new();
    floor.contacts_convex(&cap, Vec3Fx::new(Fx::ZERO, Fx::ratio(95, 100), Fx::ZERO), QuatFx::IDENTITY, &mut contacts);
    assert!(!contacts.is_empty());
    for c in contacts {
        assert_eq!(c.normal, Vec3Fx::Y);
    }
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d --test trimesh_bvh`, expect FAIL**
- [ ] **Step 3: Implement deterministic median-split `TriMesh3` BVH and internal-edge normal clamping in `bvh.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d && cargo clippy -p geom3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-3a] Add TriMesh3 BVH with internal-edge seam normal smoothing`**

---

### Task 4: `HeightField3` Grid Collision and Raycast (`[P3-3b]`)

**Files:**
- Create: `crates/geom3d/src/heightfield.rs`
- Modify: `crates/geom3d/src/lib.rs`
- Test: `crates/geom3d/tests/heightfield3.rs`

**Interfaces:**
- Consumes: `Ray3`, `RayHit3`, `Convex3`, `Contact3`, `Fx`, `Vec3Fx`
- Produces:
  - `pub struct HeightField3` (`new(cols: usize, rows: usize, cell_size: Fx, heights: Vec<Fx>) -> Result<HeightField3, Geom3dError>`, `raycast(Ray3) -> Option<RayHit3>`, `contacts_convex(&self, &Convex3, Vec3Fx, QuatFx, &mut Vec<Contact3>)`, `<= 190` lines)

- [ ] **Step 1: Write failing test `crates/geom3d/tests/heightfield3.rs`**

```rust
use fixed::{Fx, Ray3, Vec3Fx};
use geom3d::HeightField3;

#[test]
fn heightfield3_raycast_and_sphere_contact_match_cell_elevation() {
    let hf = HeightField3::new(3, 3, Fx::from_int(2), vec![Fx::ONE; 9]).unwrap();
    let ray = Ray3::new(Vec3Fx::new(Fx::from_int(2), Fx::from_int(5), Fx::from_int(-2)), Vec3Fx::new(Fx::ZERO, -Fx::ONE, Fx::ZERO), Fx::from_int(10)).unwrap();
    assert_eq!(hf.raycast(ray).unwrap().toi, Fx::from_int(4));
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d --test heightfield3`, expect FAIL**
- [ ] **Step 3: Implement `heightfield.rs` with 2D grid DDA ray traversal and overlapped-cell triangle contact queries**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d && cargo clippy -p geom3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-3b] Add HeightField3 DDA raycast and convex contact queries`**

---

### Task 5: Swept 3D Convex Shape Cast (`cast3`) (`[P3-4]`)

**Files:**
- Create: `crates/geom3d/src/cast.rs`
- Modify: `crates/geom3d/src/lib.rs`
- Test: `crates/geom3d/tests/cast3.rs`

**Interfaces:**
- Consumes: `Convex3`, `TriMesh3`, `contact_convex3`
- Produces:
  - `pub const CAST3_STEP_BUDGET: u32 = 32;`
  - `pub struct CastHit3 { pub fraction: Fx, pub point: Vec3Fx, pub normal: Vec3Fx }`
  - `pub fn cast_convex3(moving: &Convex3, start_pos: Vec3Fx, rot: QuatFx, delta: Vec3Fx, target: &Convex3, target_pos: Vec3Fx, target_rot: QuatFx) -> Option<CastHit3>`
  - `pub fn cast_against_trimesh3(moving: &Convex3, start_pos: Vec3Fx, rot: QuatFx, delta: Vec3Fx, mesh: &TriMesh3) -> Option<CastHit3>`

- [ ] **Step 1: Write failing test `crates/geom3d/tests/cast3.rs`**

```rust
use fixed::{Fx, QuatFx, Vec3Fx};
use geom3d::{Convex3, cast_convex3};

#[test]
fn cast_convex3_stops_at_exact_first_time_of_impact() {
    let sphere = Convex3::Sphere { radius: Fx::ONE };
    let wall = Convex3::Box3 { half_extents: Vec3Fx::new(Fx::from_int(4), Fx::from_int(4), Fx::ONE) };
    let hit = cast_convex3(
        &sphere,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        &wall,
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-7)),
        QuatFx::IDENTITY,
    )
    .expect("hits front of wall at z = -5, sphere center z = -5 -> fraction 0.5");
    assert!((hit.fraction.raw() - Fx::ratio(1, 2).raw()).abs() <= 16);
    assert_eq!(hit.normal, Vec3Fx::Z);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d --test cast3`, expect FAIL**
- [ ] **Step 3: Implement conservative advancement `cast3` bounded by `CAST3_STEP_BUDGET`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d && cargo clippy -p geom3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-4] Add bounded conservative-advancement 3D convex shape casts`**

---

### Task 6: `crates/physics3d` Trait Seam and Base Conformance Suite (`[P3-5]`)

**Files:**
- Create: `crates/physics3d/Cargo.toml`, `crates/physics3d/src/lib.rs`, `crates/physics3d/src/types.rs`, `crates/physics3d/src/backend.rs`, `crates/physics3d/src/conformance.rs`
- Test: `crates/physics3d/tests/trait_seam.rs`

**Interfaces:**
- Consumes: `WorldPos3`, `Vec3Fx`, `QuatFx`, `game::StateHasher`, `geom3d::{Convex3, TriMesh3, HeightField3}`
- Produces:
  - `Body3dId(pub u64)`, `Collider3dId(pub u64)`, `Joint3dId(pub u64)`, `Pose3 { pub position: WorldPos3, pub rotation: QuatFx }`, `Velocity3 { pub linear: Vec3Fx, pub angular: Vec3Fx }`
  - `Physics3dConfig`, `Body3dDef`, `Collider3dDef`, `CollisionFilter`, `Physics3dEvent`
  - `pub trait Physics3dBackend: Clone + Serialize + DeserializeOwned` (`step`, `add_body`, `remove_body`, `add_collider`, `body_state`, `set_kinematic_target`, `body_frame_displacement(Body3dId) -> Vec3Fx`, `raycast`, `shape_cast`, `hash_into`)
  - Base rigid-body/stack/checkpoint conformance helpers in `conformance.rs` (extended incrementally in `[P3-7a]`, `[P3-7b]`, and `[P3-8]` as CCD, joints, and character types land; `<= 250` lines)
- Gate flag: `--allow-new-member physics3d`

- [ ] **Step 1: Write failing test `crates/physics3d/tests/trait_seam.rs`**

```rust
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use physics3d::{Body3dId, Physics3dConfig, Pose3};

#[test]
fn physics3d_config_validates_tick_rate_and_origin() {
    let cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    assert_eq!(cfg.gravity, Vec3Fx::new(Fx::ZERO, Fx::ratio(-981, 100), Fx::ZERO));
    let pose = Pose3 { position: WorldPos3::ORIGIN, rotation: QuatFx::IDENTITY };
    assert_eq!(Body3dId(1), Body3dId(1));
    assert_eq!(pose.rotation, QuatFx::IDENTITY);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d`, expect FAIL**
- [ ] **Step 3: Create `crates/physics3d` with types, `Physics3dBackend`, and base `conformance.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d && cargo clippy -p physics3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-5] Create crates/physics3d trait seam and base conformance suite`**

---

### Task 7: `FixedPhysics3d` World Storage, Broadphase, and Contact Manifolds (`[P3-6a]`)

**Files:**
- Create: `crates/physics3d/src/world.rs`
- Modify: `crates/physics3d/src/lib.rs`
- Test: `crates/physics3d/tests/world_broadphase.rs`

**Interfaces:**
- Consumes: `Physics3dBackend`, `geom3d`
- Produces:
  - `FixedPhysics3d` deterministic `BTreeMap` body/collider storage, kinematic displacement tracking (`body_frame_displacement`), spatial-hash broadphase, and sorted narrowphase contact manifold collection (`<= 240` lines)

- [ ] **Step 1: Write failing test `crates/physics3d/tests/world_broadphase.rs`**

```rust
use fixed::{Fx, Vec3Fx, WorldPos3};
use physics3d::{FixedPhysics3d, Physics3dConfig};

#[test]
fn broadphase_collects_sorted_manifold_pairs_deterministically() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let pairs = w.insert_two_overlapping_boxes_and_collect_manifolds(Vec3Fx::new(Fx::ratio(1, 2), Fx::ZERO, Fx::ZERO));
    assert_eq!(pairs.len(), 1);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d --test world_broadphase`, expect FAIL**
- [ ] **Step 3: Implement `world.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d && cargo clippy -p physics3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-6a] Add FixedPhysics3d world storage, broadphase, and contact manifolds`**

---

### Task 8: Fixed-Point 3D Sequential-Impulse Normal and Friction Solver (`[P3-6b]`)

**Files:**
- Create: `crates/physics3d/src/solver.rs`
- Modify: `crates/physics3d/src/world.rs`, `crates/physics3d/src/lib.rs`
- Test: `crates/physics3d/tests/solver_stacks.rs`

**Interfaces:**
- Consumes: `FixedPhysics3d` manifolds
- Produces:
  - 3D inertia tensor integration, persistent warm-started normal + 2-axis tangent Coulomb friction sequential-impulse solver, and Baumgarte/split-impulse penetration stabilization (`<= 250` lines)

- [ ] **Step 1: Write failing test `crates/physics3d/tests/solver_stacks.rs`**

```rust
use fixed::Fx;
use physics3d::{FixedPhysics3d, conformance};

#[test]
fn three_box_stack_rests_stably_on_floor_without_drifting() {
    let top_y = conformance::run_three_box_stack_ticks::<FixedPhysics3d>(180);
    assert!((top_y - Fx::ratio(5, 2)).abs() <= Fx::ratio(1, 10));
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d --test solver_stacks`, expect FAIL**
- [ ] **Step 3: Implement `solver.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d && cargo clippy -p physics3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-6b] Implement FixedPhysics3d sequential-impulse normal and friction solver`**

---

### Task 9: Island Sleeping, Sensors, Ray/Shape Queries, and Checkpoints (`[P3-6c]`)

**Files:**
- Create: `crates/physics3d/src/sleep_queries.rs`
- Modify: `crates/physics3d/src/world.rs`, `crates/physics3d/src/lib.rs`
- Test: `crates/physics3d/tests/solver_and_checkpoints.rs`

**Interfaces:**
- Consumes: `FixedPhysics3d`, `Physics3dBackend`
- Produces:
  - Island sleeping/waking, sensor enter/exit `Physics3dEvent` ordering, world `raycast` and `shape_cast`, `hash_into`, and full `Physics3dBackend` implementation with exact `Serialize`/`Deserialize` checkpoint continuation (`<= 240` lines)

- [ ] **Step 1: Write failing test `crates/physics3d/tests/solver_and_checkpoints.rs`**

```rust
use game::StateHasher;
use physics3d::{FixedPhysics3d, conformance};

#[test]
fn checkpoint_restore_matches_uninterrupted_stack_hashes() {
    let (full_hash, restored_hash) = conformance::verify_three_box_stack_checkpoint::<FixedPhysics3d>(120, 300);
    assert_eq!(full_hash, restored_hash);
    let mut h = StateHasher::new();
    conformance::verify_sleeping_pile_settles::<FixedPhysics3d>(&mut h);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d --test solver_and_checkpoints`, expect FAIL**
- [ ] **Step 3: Implement `sleep_queries.rs` and complete `impl Physics3dBackend for FixedPhysics3d`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d && cargo clippy -p physics3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-6c] Add FixedPhysics3d sleeping, sensors, casts, and exact checkpoints`**

---

### Task 10: Relative-Motion 3D Continuous Collision Detection (`[P3-7a]`)

**Files:**
- Create: `crates/physics3d/src/ccd.rs`
- Modify: `crates/physics3d/src/world.rs`, `crates/physics3d/src/conformance.rs`, `crates/physics3d/src/lib.rs`
- Test: `crates/physics3d/tests/ccd3d.rs`

**Interfaces:**
- Consumes: `FixedPhysics3d`, `geom3d::cast_convex3`
- Produces:
  - Relative-motion sub-stepped CCD preventing both fast-vs-static and opposing fast-vs-fast (`ccd: true` pair) tunneling (`<= 190` lines)

- [ ] **Step 1: Write failing test `crates/physics3d/tests/ccd3d.rs`**

```rust
use fixed::{Fx, Vec3Fx};
use physics3d::{FixedPhysics3d, conformance};

#[test]
fn ccd_catches_head_on_fast_moving_pair() {
    let collided = conformance::run_head_on_ccd_pair::<FixedPhysics3d>(
        Vec3Fx::new(Fx::from_int(40), Fx::ZERO, Fx::ZERO),
        Vec3Fx::new(Fx::from_int(-40), Fx::ZERO, Fx::ZERO),
        Fx::ratio(1, 5),
    );
    assert!(collided, "opposing 40 m/s 0.2m bullets must collide, never tunnel");
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d --test ccd3d`, expect FAIL**
- [ ] **Step 3: Implement `ccd.rs` and add `run_head_on_ccd_pair` to `conformance.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d && cargo clippy -p physics3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-7a] Add relative-motion 3D continuous collision detection`**

---

### Task 11: 3D Ball, Hinge, Slider, and Fixed Joints (`[P3-7b]`)

**Files:**
- Create: `crates/physics3d/src/joints.rs`
- Modify: `crates/physics3d/src/backend.rs`, `crates/physics3d/src/world.rs`, `crates/physics3d/src/conformance.rs`, `crates/physics3d/src/lib.rs`
- Test: `crates/physics3d/tests/joints3d.rs`

**Interfaces:**
- Consumes: `FixedPhysics3d`, `Physics3dBackend`
- Produces:
  - `Joint3dDef` (`Ball`, `Hinge { axis: Vec3Fx, limits: Option<[Angle; 2]> }`, `Slider { axis: Vec3Fx, limits: Option<[Fx; 2]> }`, `Fixed`)
  - `Physics3dBackend::{add_joint, remove_joint}` and constraint velocity/position projection in `joints.rs` (`<= 240` lines)

- [ ] **Step 1: Write failing test `crates/physics3d/tests/joints3d.rs`**

```rust
use fixed::WorldPos3;
use physics3d::{FixedPhysics3d, conformance};

#[test]
fn hinge_and_slider_joints_respect_angular_and_linear_limits() {
    conformance::verify_hinge_door_limits::<FixedPhysics3d>(WorldPos3::ORIGIN);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d --test joints3d`, expect FAIL**
- [ ] **Step 3: Implement `joints.rs`, add `add_joint`/`remove_joint` to `Physics3dBackend`, and add `verify_hinge_door_limits` to `conformance.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d && cargo clippy -p physics3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-7b] Add 3D ball, hinge, slider, and fixed constraint solvers`**

---

### Task 12: 3D Kinematic Character Controller with Moving-Platform Carry (`[P3-8]`)

**Files:**
- Create: `crates/physics3d/src/character.rs`, `crates/physics3d/src/spatial.rs`
- Modify: `crates/physics3d/src/conformance.rs`, `crates/physics3d/src/lib.rs`, `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`
- Test: `crates/physics3d/tests/character3d.rs`

**Interfaces:**
- Consumes: `Physics3dBackend::body_frame_displacement`, `Convex3::CapsuleY`, `Angle`, `SpatialWorld3d`
- Produces:
  - `pub struct Character3dConfig { pub half_height: Fx, pub radius: Fx, pub max_slope: Angle, pub max_step_height: Fx, pub snap_down: Fx, pub skin_width: Fx }`
  - `pub struct Character3dState { pub position: WorldPos3, pub grounded: bool, pub ground_normal: Vec3Fx, pub ground_body: Option<Body3dId>, pub hit_wall: bool, pub hit_ceiling: bool }` (serialized through `game::serde_pos3` and `game::serde_vec3` in `Game::State` so `move_character_3d` carries the character by `world.body_frame_displacement(prev_ground)` on moving platforms before sweeping `desired_delta`)
  - `pub fn move_character_3d<B: Physics3dBackend>(world: &B, cfg: &Character3dConfig, state: &mut Character3dState, desired_delta: Vec3Fx, filter: CollisionFilter)`
  - `FixedPhysics3d::describe_spatial(&self, out: &mut SpatialWorld3d)` and `linterna` feature `physics3d = ["dep:physics3d", "dep:geom3d"]` (not in `default`)
- Gate flag: `--allow-protected-edits crates/linterna/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/physics3d/tests/character3d.rs`**

```rust
use fixed::{Angle, Fx};
use physics3d::{Character3dConfig, FixedPhysics3d, conformance};

#[test]
fn character3d_climbs_stairs_rides_platforms_and_slides_steep_slopes() {
    let cfg = Character3dConfig {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
        max_slope: Angle::from_degrees(45),
        max_step_height: Fx::ratio(35, 100),
        snap_down: Fx::ratio(2, 5),
        skin_width: Fx::ratio(1, 50),
    };
    conformance::verify_character_stairs_platforms_walls_and_slopes::<FixedPhysics3d>(&cfg);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d --test character3d`, expect FAIL**
- [ ] **Step 3: Implement `character.rs` (moving-platform carry + sweep-and-slide + up-over-down stair step + ground snap), `spatial.rs`, and `conformance.rs` character tests**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d -p linterna --features physics3d && cargo check -p linterna --no-default-features`, expect PASS**
- [ ] **Step 5: Commit `[P3-8] Add 3D kinematic character controller with platform carry and SpatialWorld3d`**

---

### Task 13: `Arena3d` Full 3D Physics + 2-Player Rollback `netplay::sync_test` (`[P3-9]`)

**Files:**
- Modify: `crates/samples/Cargo.toml`, `crates/samples/src/arena_3d.rs`
- Test: `crates/samples/tests/arena_3d_physics_netplay.rs`, `crates/samples/tests/suite/main.rs`

**Interfaces:**
- Consumes: `linterna::physics3d::*`, `netplay::sync_test`
- Produces:
  - `samples` feature `d3 = ["linterna/d3", "linterna/physics3d"]` (behind `d3`, so the 2D garden game in `web` does not compile it) and `netplay = { path = "../netplay" }` added under `[dev-dependencies]` in `crates/samples/Cargo.toml`
  - `Arena3d` upgraded with `FixedPhysics3d`, `move_character_3d` over stairs/ramps, knockable dynamic physics crates, `NETPLAY = Netplay::players(2, 2)`, and `spatial_3d` collider reporting
- Gate flag: `--allow-protected-edits crates/samples/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/samples/tests/arena_3d_physics_netplay.rs` and append `mod arena_3d_physics_netplay` to `crates/samples/tests/suite/main.rs`**

```rust
use netplay::{InputScript, sync_test};
use samples::arena_3d::{Arena3d, Config};

#[test]
fn arena3d_physics_passes_netplay_sync_test() {
    let cfg = serde_json::to_value(Config::default()).unwrap();
    let script = InputScript::new(99);
    sync_test::<Arena3d>(cfg, 42, 240, 4, &script).expect("rollback netplay parity");
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p samples --features d3 --test samples_tests -- arena_3d_physics_netplay::`, expect FAIL**
- [ ] **Step 3: Wire `FixedPhysics3d`, `move_character_3d`, and `NETPLAY` into `Arena3d`**
- [ ] **Step 4: Run full Track 5 verification (including `wasm32` check)**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p geom3d -p physics3d -p samples --features d3 && cargo check -p physics3d --target wasm32-unknown-unknown && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check`
Expected: PASS.

- [ ] **Step 5: Commit `[P3-9] Upgrade Arena3d with FixedPhysics3d character movement and rollback netplay`**
