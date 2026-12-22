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
- Fast bullet tunneling when *both* 3D dynamic bodies move toward each other with `ccd: true` (`v_a = +40 m/s`, `v_b = -40 m/s`, thickness `0.2 m` at `60 Hz`): relative swept cast must catch first time-of-impact instead of passing through; pinned in Task 7 (`ccd_catches_head_on_fast_moving_pair`).
- 3D character controller climbing `0.30 m` stair steps vs hitting a `0.60 m` wall vs sliding down a `55 deg` unwalkable slope (`max_slope = 45 deg`, `max_step = 0.35 m`): must step smoothly onto `0.30 m` stairs, block horizontally on `0.60 m` walls without launching upward, and slide down `55 deg` slopes; pinned in Task 8 (`character3d_climbs_stairs_blocks_walls_and_slides_steep_slopes`).
- Checkpoint save/restore mid-stack-settle and rollback `netplay::sync_test`: restoring a serialized `FixedPhysics3d` checkpoint at tick 120 must produce the exact per-tick `StateHash` through tick 300 as an uninterrupted run; pinned in Tasks 6 and 9 (`checkpoint_restore_matches_uninterrupted_stack_hashes`, `arena3d_physics_passes_netplay_sync_test`).

## File Structure

- Create: `crates/geom3d/Cargo.toml`, `crates/geom3d/src/lib.rs`, `crates/geom3d/src/shapes.rs`, `crates/geom3d/src/gjk_epa.rs`, `crates/geom3d/src/bvh.rs`, `crates/geom3d/src/cast.rs`
- Create: `crates/physics3d/Cargo.toml`, `crates/physics3d/src/lib.rs`, `crates/physics3d/src/types.rs`, `crates/physics3d/src/backend.rs`, `crates/physics3d/src/conformance.rs`, `crates/physics3d/src/solver.rs`, `crates/physics3d/src/ccd_joints.rs`, `crates/physics3d/src/character.rs`, `crates/physics3d/src/spatial.rs`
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

### Task 3: Static `TriMesh3` BVH, Internal-Edge Smoothing, and `HeightField3` (`[P3-3]`)

**Files:**
- Create: `crates/geom3d/src/bvh.rs`
- Modify: `crates/geom3d/src/lib.rs`
- Test: `crates/geom3d/tests/trimesh_bvh.rs`

**Interfaces:**
- Consumes: `Aabb3`, `Ray3`, `RayHit3`, `Convex3`, `Contact3`
- Produces:
  - `pub struct TriMesh3` (`build(vertices: Vec<Vec3Fx>, triangles: Vec<[u32; 3]>) -> Result<TriMesh3, Geom3dError>`, precomputing flat BVH nodes and shared internal-edge adjacency mask so internal seam contacts clamp normals toward face normals)
  - `pub struct HeightField3` (`new(cols: usize, rows: usize, cell_size: Fx, heights: Vec<Fx>) -> Result<HeightField3, Geom3dError>`)
  - `TriMesh3::{raycast(Ray3) -> Option<(u32, RayHit3)>, contacts_convex(&self, &Convex3, Vec3Fx, QuatFx, &mut Vec<Contact3>)}` and matching `HeightField3` queries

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
    // Directly straddling the diagonal seam x == z with slight penetration: normal must stay purely +Y, zero horizontal snag!
    floor.contacts_convex(&cap, Vec3Fx::new(Fx::ZERO, Fx::ratio(95, 100), Fx::ZERO), QuatFx::IDENTITY, &mut contacts);
    assert!(!contacts.is_empty());
    for c in contacts {
        assert_eq!(c.normal.x, Fx::ZERO);
        assert_eq!(c.normal.z, Fx::ZERO);
        assert_eq!(c.normal.y, Fx::ONE);
    }
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d --test trimesh_bvh`, expect FAIL**
- [ ] **Step 3: Implement deterministic median-split `TriMesh3` BVH, internal-edge normal clamping, and `HeightField3`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p geom3d && cargo clippy -p geom3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-3] Add TriMesh3 BVH with seam-normal smoothing and HeightField3`**

---

### Task 4: Swept 3D Convex Shape Cast (`cast3`) (`[P3-4]`)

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

### Task 5: `crates/physics3d` Trait Seam and Executable Conformance Suite (`[P3-5]`)

**Files:**
- Create: `crates/physics3d/Cargo.toml`, `crates/physics3d/src/lib.rs`, `crates/physics3d/src/types.rs`, `crates/physics3d/src/backend.rs`, `crates/physics3d/src/conformance.rs`
- Test: `crates/physics3d/tests/trait_seam.rs`

**Interfaces:**
- Consumes: `WorldPos3`, `Vec3Fx`, `QuatFx`, `StateHasher`, `geom3d::{Convex3, TriMesh3, HeightField3}`
- Produces:
  - `Body3dId(pub u64)`, `Collider3dId(pub u64)`, `Joint3dId(pub u64)`, `Pose3 { pub position: WorldPos3, pub rotation: QuatFx }`, `Velocity3 { pub linear: Vec3Fx, pub angular: Vec3Fx }`
  - `Physics3dConfig`, `Body3dDef`, `Collider3dDef`, `CollisionFilter`, `Physics3dEvent`
  - `pub trait Physics3dBackend: Clone + Serialize + DeserializeOwned` (`step`, `add_body`, `remove_body`, `body_state`, `set_kinematic_target`, `raycast`, `shape_cast`, `hash_into`)
  - `physics3d::conformance::run_all<B: Physics3dBackend>()`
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
- [ ] **Step 3: Create `crates/physics3d` with types, `Physics3dBackend`, and `conformance.rs` fixture suite**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d && cargo clippy -p physics3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-5] Create crates/physics3d trait seam and conformance suite`**

---

### Task 6: Fixed-Point 3D Rigid-Body Solver, Sleeping, and Checkpoints (`[P3-6]`)

**Files:**
- Create: `crates/physics3d/src/solver.rs`
- Modify: `crates/physics3d/src/lib.rs`
- Test: `crates/physics3d/tests/solver_and_checkpoints.rs`

**Interfaces:**
- Consumes: `Physics3dBackend`, `geom3d`
- Produces:
  - `pub struct FixedPhysics3d` implementing `Physics3dBackend` (spatial hash / dynamic AABB broadphase, persistent contact warm-starting keyed by `(Collider3dId, Collider3dId)`, Coulomb tangent friction pyramid, island sleeping, sensors, and exact `Serialize`/`Deserialize` checkpoint continuation)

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
- [ ] **Step 3: Implement `FixedPhysics3d` in `solver.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d && cargo clippy -p physics3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-6] Implement FixedPhysics3d sequential-impulse solver, sleeping, and checkpoints`**

---

### Task 7: Relative-Motion 3D CCD and Ball/Hinge/Slider/Fixed Joints (`[P3-7]`)

**Files:**
- Create: `crates/physics3d/src/ccd_joints.rs`
- Modify: `crates/physics3d/src/solver.rs`, `crates/physics3d/src/lib.rs`
- Test: `crates/physics3d/tests/ccd_and_joints.rs`

**Interfaces:**
- Consumes: `FixedPhysics3d`, `geom3d::cast_convex3`
- Produces:
  - `Joint3dDef` (`Ball`, `Hinge { axis: Vec3Fx, limits: Option<[Angle; 2]> }`, `Slider { axis: Vec3Fx, limits: Option<[Fx; 2]> }`, `Fixed`)
  - Relative-motion sub-stepped CCD preventing both fast-vs-static and fast-vs-fast (`ccd: true` pair) tunneling

- [ ] **Step 1: Write failing test `crates/physics3d/tests/ccd_and_joints.rs`**

```rust
use fixed::{Fx, Vec3Fx, WorldPos3};
use physics3d::{FixedPhysics3d, conformance};

#[test]
fn ccd_catches_head_on_fast_moving_pair() {
    let collided = conformance::run_head_on_ccd_pair::<FixedPhysics3d>(
        Vec3Fx::new(Fx::from_int(40), Fx::ZERO, Fx::ZERO),
        Vec3Fx::new(Fx::from_int(-40), Fx::ZERO, Fx::ZERO),
        Fx::ratio(1, 5),
    );
    assert!(collided, "opposing 40 m/s 0.2m bullets must collide, never tunnel");
    conformance::verify_hinge_door_limits::<FixedPhysics3d>(WorldPos3::ORIGIN);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d --test ccd_and_joints`, expect FAIL**
- [ ] **Step 3: Implement relative-motion CCD and 3D joints in `ccd_joints.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d && cargo clippy -p physics3d --all-targets -- -D warnings`, expect PASS**
- [ ] **Step 5: Commit `[P3-7] Add relative-motion 3D CCD and ball/hinge/slider/fixed joints`**

---

### Task 8: 3D Kinematic Character Controller (`[P3-8]`)

**Files:**
- Create: `crates/physics3d/src/character.rs`, `crates/physics3d/src/spatial.rs`
- Modify: `crates/physics3d/src/lib.rs`, `crates/linterna/Cargo.toml`, `crates/linterna/src/lib.rs`
- Test: `crates/physics3d/tests/character3d.rs`

**Interfaces:**
- Consumes: `Physics3dBackend`, `Convex3::CapsuleY`, `Angle`, `SpatialWorld3d`
- Produces:
  - `pub struct Character3dConfig { pub half_height: Fx, pub radius: Fx, pub max_slope: Angle, pub max_step_height: Fx, pub snap_down: Fx, pub skin_width: Fx }`
  - `pub struct Character3dMove { pub position: WorldPos3, pub grounded: bool, pub ground_normal: Vec3Fx, pub ground_body: Option<Body3dId>, pub hit_wall: bool, pub hit_ceiling: bool }`
  - `pub fn move_character_3d<B: Physics3dBackend>(world: &B, cfg: &Character3dConfig, pos: WorldPos3, desired_delta: Vec3Fx, filter: CollisionFilter) -> Character3dMove`
  - `FixedPhysics3d::describe_spatial(&self, out: &mut SpatialWorld3d)` and `linterna` feature `physics3d = ["dep:physics3d", "dep:geom3d"]`
- Gate flag: `--allow-protected-edits crates/linterna/Cargo.toml`

- [ ] **Step 1: Write failing test `crates/physics3d/tests/character3d.rs`**

```rust
use fixed::{Angle, Fx};
use physics3d::{Character3dConfig, FixedPhysics3d, conformance};

#[test]
fn character3d_climbs_stairs_blocks_walls_and_slides_steep_slopes() {
    let cfg = Character3dConfig {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
        max_slope: Angle::from_degrees(45),
        max_step_height: Fx::ratio(35, 100),
        snap_down: Fx::ratio(2, 5),
        skin_width: Fx::ratio(1, 50),
    };
    conformance::verify_character_stairs_walls_and_slopes::<FixedPhysics3d>(&cfg);
}
```

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d --test character3d`, expect FAIL**
- [ ] **Step 3: Implement sweep-and-slide + up-over-down stair step + downward ground snap in `character.rs` and `describe_spatial` in `spatial.rs`**
- [ ] **Step 4: Run `CARGO_INCREMENTAL=0 cargo test -p physics3d -p linterna && cargo check -p linterna --no-default-features`, expect PASS**
- [ ] **Step 5: Commit `[P3-8] Add 3D kinematic character controller and SpatialWorld3d bridge`**

---

### Task 9: `Arena3d` Full 3D Physics + 2-Player Rollback `netplay::sync_test` (`[P3-9]`)

**Files:**
- Modify: `crates/samples/Cargo.toml`, `crates/samples/src/arena_3d.rs`
- Test: `crates/samples/tests/arena_3d_physics_netplay.rs`, `crates/samples/tests/suite/main.rs`

**Interfaces:**
- Consumes: `linterna::physics3d::*`, `netplay::sync_test`
- Produces:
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

- [ ] **Step 2: Run `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p samples --test samples_tests -- arena_3d_physics_netplay::`, expect FAIL**
- [ ] **Step 3: Wire `FixedPhysics3d`, `move_character_3d`, and `NETPLAY` into `Arena3d`**
- [ ] **Step 4: Run full Track 5 verification (including `wasm32` check)**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p geom3d -p physics3d -p samples && cargo check -p physics3d --target wasm32-unknown-unknown && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check`
Expected: PASS.

- [ ] **Step 5: Commit `[P3-9] Upgrade Arena3d with FixedPhysics3d character movement and rollback netplay`**
