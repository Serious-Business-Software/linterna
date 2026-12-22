# 3D Track 1: Fixed-Point 3D Math and Spatial Primitives Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build Linterna's 100% float-free 3D math, spatial query, and IEEE-754 integer bit-decoding foundation inside `crates/fixed`.

**Architecture:** Extend `crates/fixed` (zero external dependencies, already in `FLOAT_FREE_CRATES` and `DETERMINISM_CRATES`) with seven focused modules: `isqrt_u128` + `Vec3Fx`, chunked `WorldPos3` with 2D ground-plane conversion, Q2.30 canonical unit quaternions (`QuatFx`) with integer `nlerp`/`slerp`, saturating `Affine3` transforms, 3D spatial bounds/culling (`Aabb3`, `Ray3`, `Plane3`, `Frustum3`), and pure-integer IEEE-754 binary32 decoding (`ieee754`) for `.glb` simulation extraction.

**Tech Stack:** Safe Rust 2024 (`#![forbid(unsafe_code)]`), `crates/fixed`, `proptest` (dev-dependency).

**Spec:** `docs/superpowers/specs/2026-12-22-25d-3d-architecture-design.md`

## Global Constraints

- `crates/fixed` must remain 100% float-free (`no f32, no f64, no float literals`), `#![forbid(unsafe_code)]`, and zero-dependency.
- Every task corresponds to one gated step (`step/D3-<N>-<slug>` from `develop`), changing at most **300 lines** of non-test Rust source (`docs/PROCESS.md` 6.1.1).
- Existing test files under `crates/fixed/tests/**` are immutable (`PROCESS.md` 6.1f). Every task adds a new `crates/fixed/tests/<stem>.rs` file and appends the exact two-line `#[path = "../<stem>.rs"]\nmod <stem>;` entry to `crates/fixed/tests/suite/main.rs` with no blank lines, comments, or reordering (`PROCESS.md` 6.1i).
- Coordinate convention: right-handed `+X` right, `+Y` up, `-Z` forward; 2D ground `(x, y)` at `elevation` maps to 3D `(x, elevation, -y)`.
- No em dashes or emojis in source comments, docs, or `docs/LOG.md`.

## Review Focus

- `Vec3Fx::length` and `Vec3Fx::cross` at `Fx(i32::MIN)` / `Fx(i32::MAX)`: `i32::MIN.wrapping_abs()` overflows signed 32-bit if not widened to `i64`/`i128` first; pinned in Task 1 (`vec3_extremes_do_not_panic_or_wrap_length`).
- `WorldPos3::rebase` and `WorldPos::to_3d` with negative local offsets (`-0.25` units) and chunk boundary crossings: arithmetic shift must floor into `chunk - 1` with `local` in `0..1024`, and `to_3d(e).ground_2d()` must round-trip negative coordinates; pinned in Task 2 (`world3_negative_rebase_and_ground_roundtrip`).
- Antipodal quaternions `q` and `-q` in `QuatFx`: must canonicalize to the exact same bit pattern (`w > 0`, or first non-zero `x, y, z > 0` when `w == 0`) so state hashes and `slerp` shortest-arc paths never flip; pinned in Task 3 (`quat_canonicalizes_antipodal_and_zero_w_ties`).
- Near-parallel and 180-degree opposite endpoints in `QuatFx::slerp`: `dot` near `1` must avoid `0 / 0`, and opposite vectors in `QuatFx::look_rotation` (`forward = +Z, up = +Y`) must choose a deterministic orthogonal axis without returning zero; pinned in Tasks 3 and 4 (`look_rotation_handles_parallel_up_and_opposite_forward`, `quat_slerp_handles_collinear_and_antipodal_inputs`).
- IEEE-754 negative zero (`0x8000_0000`), subnormals, `NaN`, `+-Inf`, and ties-to-even midpoint rounding (`0x3780_0000` = `2^-16`, half a Q16.16 ulp): must never silently saturate `NaN`/`Inf` or bias midpoint rounding; pinned in Task 7 (`ieee754_rejects_non_finite_and_rounds_ties_to_even`).

## File Structure

- Modify: `crates/fixed/src/sqrt.rs` (add `isqrt_u128`)
- Create: `crates/fixed/src/vec3.rs` (`Vec3Fx` arithmetic, saturating ops, `dot`, `dot_wide`, `cross`, `length`, `normalize_or_zero`)
- Create: `crates/fixed/src/world3.rs` (`WorldPos3` chunked 3D coordinates, `WorldPos::to_3d`, `WorldPos3::ground_2d`)
- Create: `crates/fixed/src/quat.rs` (`QuatFx` Q2.30 unit quaternion, canonical sign, composition, vector rotation, `look_rotation`)
- Create: `crates/fixed/src/quat_interp.rs` (`QuatFx::nlerp`, `QuatFx::slerp`, `QuatFx::angle_between`)
- Create: `crates/fixed/src/affine3.rs` (`Affine3` 3x3 basis + translation, saturating with `Sat`, `from_trs`, `then`, `apply`, `inverse`)
- Create: `crates/fixed/src/spatial3.rs` (`Aabb3`, `Ray3`, `RayHit3`, `Plane3`, `Frustum3`)
- Create: `crates/fixed/src/ieee754.rs` (`Ieee754Error`, `ieee754_u32_to_fx`, `ieee754_u32_to_q30`)
- Modify: `crates/fixed/src/lib.rs` and `crates/fixed/src/operators.rs` (re-exports and `+`, `-`, `*`, `-v` operator impls for `Vec3Fx`, `WorldPos3`, and `QuatFx`)
- Modify: `crates/fixed/tests/suite/main.rs` (append one `#[path]`/`mod` pair per `fixed` task)
- Modify: `xtask/src/gate/checks/static_checks.rs` and `xtask/tests/suite/main.rs` (`[D3-G]` pre-registering all six new 3D simulation crates in `FLOAT_FREE_CRATES`)

---

### Task 1: `isqrt_u128` and `Vec3Fx` (`[D3-1]`)

**Files:**
- Modify: `crates/fixed/src/sqrt.rs`
- Create: `crates/fixed/src/vec3.rs`
- Modify: `crates/fixed/src/operators.rs`
- Modify: `crates/fixed/src/lib.rs`
- Test: `crates/fixed/tests/vec3.rs`, `crates/fixed/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Fx`, `Sat` (`crates/fixed/src/fx.rs`, `crates/fixed/src/sat.rs`)
- Produces:
  - `pub fn isqrt_u128(x: u128) -> u64` in `fixed::sqrt` (re-exported at `fixed::isqrt_u128`)
  - `pub struct Vec3Fx { pub x: Fx, pub y: Fx, pub z: Fx }` (derives `Clone, Copy, Debug, PartialEq, Eq, Hash, Default`) with constants `ZERO`, `ONE`, `X`, `Y`, `Z`, `NEG_Z` and methods `new`, `splat`, `add`, `sub`, `neg`, `scale`, `add_sat`, `sub_sat`, `scale_sat`, `dot(self, o: Vec3Fx) -> Fx`, `dot_wide(self, o: Vec3Fx) -> i128` (raw Q32.32 sum), `cross(self, o: Vec3Fx) -> Vec3Fx`, `cross_c(self, o: Vec3Fx, sat: &mut Sat) -> Vec3Fx`, `length_sq_raw(self) -> u128`, `length_raw(self) -> u64`, `length(self) -> Fx`, `normalize_or_zero(self) -> Vec3Fx`, `normalize_q30(self) -> Option<[i32; 3]>`

- [ ] **Step 1: Write the failing test in `crates/fixed/tests/vec3.rs` and register `mod vec3` in `crates/fixed/tests/suite/main.rs`**

```rust
use fixed::{Fx, Sat, Vec3Fx, isqrt_u128};

#[test]
fn right_handed_basis_cross_and_length() {
    assert_eq!(Vec3Fx::X.cross(Vec3Fx::Y), Vec3Fx::Z);
    assert_eq!(Vec3Fx::Y.cross(Vec3Fx::X), Vec3Fx::new(Fx::ZERO, Fx::ZERO, -Fx::ONE));
    let v = Vec3Fx::new(Fx::from_int(2), Fx::from_int(3), Fx::from_int(6));
    assert_eq!(v.length(), Fx::from_int(7));
    let u = v.normalize_or_zero();
    assert!((u.length().raw() - Fx::ONE.raw()).abs() <= 2);
}

#[test]
fn vec3_extremes_do_not_panic_or_wrap_length() {
    let extreme = Vec3Fx::splat(Fx(i32::MIN));
    assert_eq!(extreme.length(), Fx(i32::MAX));
    let mut sat = Sat::default();
    let c = Vec3Fx::new(Fx(i32::MAX), Fx::ZERO, Fx::ZERO)
        .cross_c(Vec3Fx::new(Fx::ZERO, Fx(i32::MAX), Fx::ZERO), &mut sat);
    assert_eq!(c.z, Fx(i32::MAX));
    assert!(sat.0 >= 1);
    assert_eq!(isqrt_u128(u128::MAX), u64::MAX);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed --test fixed_tests -- vec3::`
Expected: FAIL to compile (`unresolved imports fixed::Vec3Fx, fixed::isqrt_u128`).

- [ ] **Step 3: Implement `isqrt_u128` and `Vec3Fx`**

Use `x.isqrt() as u64` in `sqrt.rs` (Rust 1.95 std integer `isqrt`). Compute `length_sq_raw` as `u128` sum of `(c.0 as i128).unsigned_abs().pow(2)` so `Fx(i32::MIN)` never overflows. Compute `cross_c` in `i128` (`(ay * bz - az * by) >> 16`) narrowed through `sat.narrow_wide`. Add `+`, `-`, `Neg`, and `Mul<Fx>` in `operators.rs`. Keep total added source lines under 160.

- [ ] **Step 4: Run tests and static checks**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed && cargo clippy -p fixed --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/fixed/src/sqrt.rs crates/fixed/src/vec3.rs crates/fixed/src/operators.rs crates/fixed/src/lib.rs crates/fixed/tests/vec3.rs crates/fixed/tests/suite/main.rs
git commit -m "[D3-1] Add isqrt_u128 and Vec3Fx fixed-point 3D vectors"
```

---

### Task 2: `WorldPos3` and 2D Ground-Plane Bridge (`[D3-2]`)

**Files:**
- Create: `crates/fixed/src/world3.rs`
- Modify: `crates/fixed/src/world.rs`
- Modify: `crates/fixed/src/lib.rs`
- Test: `crates/fixed/tests/world3.rs`, `crates/fixed/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Fx`, `Vec2Fx`, `Vec3Fx`, `WorldPos`, `CHUNK_SHIFT`, `CHUNK_MASK`, `MAX_CHUNK_DELTA`
- Produces:
  - `pub struct WorldPos3 { pub chunk: [i32; 3], pub local: [Fx; 3] }` (derives `Clone, Copy, Debug, PartialEq, Eq, Hash, Default`)
  - `WorldPos3::{ORIGIN, rebase, from_units(Fx, Fx, Fx), offset(Vec3Fx), delta_to(WorldPos3) -> Vec3Fx, delta_raw(WorldPos3) -> [i64; 3], ground_2d(self) -> (WorldPos, Fx)}`
  - `WorldPos::to_3d(self, elevation: Fx) -> WorldPos3`

- [ ] **Step 1: Write the failing test in `crates/fixed/tests/world3.rs` and register `mod world3` in `crates/fixed/tests/suite/main.rs`**

```rust
use fixed::{Fx, Vec2Fx, Vec3Fx, WorldPos, WorldPos3};

#[test]
fn world3_negative_rebase_and_ground_roundtrip() {
    let p2 = WorldPos::from_units(Fx::ratio(-1025, 4), Fx::ratio(4099, 2));
    let elev = Fx::ratio(-15, 2);
    let p3 = p2.to_3d(elev);
    assert!(p3.local.iter().all(|c| c.raw() >= 0 && c.raw() < (1 << 26)));
    let (back2, back_elev) = p3.ground_2d();
    assert_eq!(back2, p2);
    assert_eq!(back_elev, elev);
    // 2D +Y (north) maps to 3D -Z.
    let north = WorldPos::from_units(Fx::ZERO, Fx::from_int(5)).to_3d(Fx::ZERO);
    assert_eq!(WorldPos3::ORIGIN.delta_to(north), Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-5)));
}

#[test]
fn world3_delta_raw_retains_precision_across_many_chunks() {
    let a = WorldPos3 { chunk: [100_000, -50, 200_000], local: [Fx::ONE, Fx::ZERO, Fx::ratio(1, 4)] };
    let b = a.offset(Vec3Fx::new(Fx::ratio(3, 8), Fx::from_int(-2), Fx::ratio(-5, 8)));
    assert_eq!(a.delta_raw(b), [Fx::ratio(3, 8).raw() as i64, Fx::from_int(-2).raw() as i64, Fx::ratio(-5, 8).raw() as i64]);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed --test fixed_tests -- world3::`
Expected: FAIL to compile (`WorldPos3` and `to_3d` missing).

- [ ] **Step 3: Implement `WorldPos3` and the 2D-to-3D ground bridge**

For `WorldPos::to_3d(self, elevation)`: compute exact 2D `z = -y` by negating `(chunk[1], local[1])` in `i64` (`raw_z = -((i64::from(chunk[1]) << 26) + i64::from(local[1].0))`), splitting `chunk_z = (raw_z >> 26) as i32` (wrapping) and `local_z = Fx((raw_z as i32) & CHUNK_MASK)` so multi-chunk negative coordinates round-trip losslessly without `i32` overflow. Compute `delta_raw` as `(i64::from(other.chunk[i]) - i64::from(self.chunk[i])) * (1i64 << 26) + (i64::from(other.local[i].0) - i64::from(self.local[i].0))`.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed && cargo clippy -p fixed --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/fixed/src/world3.rs crates/fixed/src/world.rs crates/fixed/src/lib.rs crates/fixed/tests/world3.rs crates/fixed/tests/suite/main.rs
git commit -m "[D3-2] Add chunked WorldPos3 and 2D ground-plane bridge"
```

---

### Task 3: `QuatFx` Q2.30 Unit Quaternions and Rotations (`[D3-3]`)

**Files:**
- Create: `crates/fixed/src/quat.rs`
- Modify: `crates/fixed/src/operators.rs`
- Modify: `crates/fixed/src/lib.rs`
- Test: `crates/fixed/tests/quat.rs`, `crates/fixed/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Angle`, `Fx`, `Vec3Fx`, `isqrt_u128`
- Produces:
  - `pub struct QuatFx { x: i32, y: i32, z: i32, w: i32 }` (Q2.30 components, `QuatFx::ONE_Q30 = 1 << 30`, `QuatFx::IDENTITY`)
  - Accessors `x_q30`, `y_q30`, `z_q30`, `w_q30`, `components_q30(self) -> [i32; 4]`
  - Constructors `from_q30_normalized(x: i32, y: i32, z: i32, w: i32) -> QuatFx`, `from_axis_angle(axis: Vec3Fx, angle: Angle) -> QuatFx`, `from_yaw_pitch_roll(yaw: Angle, pitch: Angle, roll: Angle) -> QuatFx`, `look_rotation(forward: Vec3Fx, up: Vec3Fx) -> QuatFx`
  - Operations `conjugate(self) -> QuatFx`, `mul(self, rhs: QuatFx) -> QuatFx`, `rotate(self, v: Vec3Fx) -> Vec3Fx`, `dot_q30(self, rhs: QuatFx) -> i64`

- [ ] **Step 1: Write the failing test in `crates/fixed/tests/quat.rs` and register `mod quat` in `crates/fixed/tests/suite/main.rs`**

```rust
use fixed::{Angle, Fx, QuatFx, Vec3Fx};

#[test]
fn quat_canonicalizes_antipodal_and_zero_w_ties() {
    let q1 = QuatFx::from_q30_normalized(0, 0, 0, -QuatFx::ONE_Q30);
    assert_eq!(q1, QuatFx::IDENTITY);
    let half_x_pos = QuatFx::from_q30_normalized(QuatFx::ONE_Q30, 0, 0, 0);
    let half_x_neg = QuatFx::from_q30_normalized(-QuatFx::ONE_Q30, 0, 0, 0);
    assert_eq!(half_x_pos, half_x_neg);
    assert!(half_x_pos.x_q30() > 0);
}

#[test]
fn axis_angle_and_look_rotation_follow_right_handed_neg_z_forward() {
    let turn_left = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN);
    let f = turn_left.rotate(Vec3Fx::NEG_Z);
    assert!((f.x.raw() + Fx::ONE.raw()).abs() <= 4);
    assert!(f.z.raw().abs() <= 4);
}

#[test]
fn look_rotation_handles_parallel_up_and_opposite_forward() {
    // Looking straight +Z (180 deg from rest -Z) must turn around +Y without collapsing to zero.
    let back = QuatFx::look_rotation(Vec3Fx::Z, Vec3Fx::Y);
    let r = back.rotate(Vec3Fx::NEG_Z);
    assert!((r.z.raw() - Fx::ONE.raw()).abs() <= 8);
    // Looking straight up (+Y) with parallel up (+Y) must pick a valid fallback up and stay unit-length.
    let up_q = QuatFx::look_rotation(Vec3Fx::Y, Vec3Fx::Y);
    let r_up = up_q.rotate(Vec3Fx::NEG_Z);
    assert!((r_up.y.raw() - Fx::ONE.raw()).abs() <= 8);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed --test fixed_tests -- quat::`
Expected: FAIL to compile (`QuatFx` missing).

- [ ] **Step 3: Implement `QuatFx`**

Pin the canonical hemisphere rule in `from_q30_wide(x: i128, y: i128, z: i128, w: i128)`: compute `len = isqrt_u128(x^2 + y^2 + z^2 + w^2)`; if `len == 0`, return `IDENTITY`; divide `((c << 30) / len)` with symmetric nearest rounding; if `(w < 0) || (w == 0 && (x < 0 || (x == 0 && (y < 0 || (y == 0 && z < 0)))))`, negate all four components. Implement `from_axis_angle` using half-angle `Angle(angle.0 >> 1)` (choosing the canonical hemisphere automatically). Implement `look_rotation(forward, up)` orthonormalizing `f = forward.normalize_or_zero()` (defaulting to `NEG_Z` if zero), falling back from `up` to `Vec3Fx::Z` (or `Vec3Fx::X`) when `|f x up|` is near zero, building orthonormal columns `[right, true_up, -f]`, and extracting `QuatFx` via Shepperd's largest-trace branch in `i128`.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed && cargo clippy -p fixed --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/fixed/src/quat.rs crates/fixed/src/operators.rs crates/fixed/src/lib.rs crates/fixed/tests/quat.rs crates/fixed/tests/suite/main.rs
git commit -m "[D3-3] Add canonical Q2.30 QuatFx rotations and look_rotation"
```

---

### Task 4: `QuatFx::nlerp`, `QuatFx::slerp`, and `angle_between` (`[D3-4]`)

**Files:**
- Create: `crates/fixed/src/quat_interp.rs`
- Modify: `crates/fixed/src/lib.rs`
- Test: `crates/fixed/tests/quat_interp.rs`, `crates/fixed/tests/suite/main.rs`

**Interfaces:**
- Consumes: `QuatFx`, `Angle`, `Fx`, `isqrt_u128`
- Produces:
  - `QuatFx::nlerp(self, to: QuatFx, t: Fx) -> QuatFx`
  - `QuatFx::slerp(self, to: QuatFx, t: Fx) -> QuatFx`
  - `QuatFx::angle_between(self, other: QuatFx) -> Angle` (unsigned shortest-arc angle in `0..=Angle::HALF_TURN`)

- [ ] **Step 1: Write the failing test in `crates/fixed/tests/quat_interp.rs` and register `mod quat_interp` in `crates/fixed/tests/suite/main.rs`**

```rust
use fixed::{Angle, Fx, QuatFx, Vec3Fx};

#[test]
fn slerp_moves_at_constant_angular_speed() {
    let a = QuatFx::IDENTITY;
    let b = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(120));
    for step in 0..=4 {
        let q = a.slerp(b, Fx::ratio(step, 4));
        let expected = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(30 * step));
        let diff = q.angle_between(expected).to_degrees_fx();
        assert!(diff.abs() <= Fx::ratio(1, 50));
    }
}

#[test]
fn quat_slerp_handles_collinear_and_antipodal_inputs() {
    let q = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(45));
    assert_eq!(q.slerp(q, Fx::ratio(1, 2)), q);
    // 180-degree rotation around Y: midpoint must be 90 degrees, never NaN or zero.
    let half = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::HALF_TURN);
    let mid = QuatFx::IDENTITY.slerp(half, Fx::ratio(1, 2));
    assert!((mid.angle_between(QuatFx::IDENTITY).to_degrees_fx().raw() - Fx::from_int(90).raw()).abs() <= 64);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed --test fixed_tests -- quat_interp::`
Expected: FAIL to compile (`slerp`, `nlerp`, `angle_between` missing).

- [ ] **Step 3: Implement `nlerp`, `slerp`, and `angle_between`**

Clamp `t` to `0..=Fx::ONE`. Compute signed `dot = self.dot_q30(to)`; if `dot < 0`, negate `to`'s raw `[i32; 4]` components for shortest-arc blending (before final canonical re-normalization). Compute half-angle `theta_half` via `Angle::atan2` on `(sin_half, cos_half)` in Q16.16/Q30 (`sin_half = isqrt_u128(1<<60 - dot^2)`). When `cos_half > (1 << 30) - (1 << 18)` (within ~0.09 degrees), delegate to `nlerp`; when `sin_half == 0` and `dot <= 0`, pick deterministic orthogonal axis perpendicular to `self` so a 180-degree slerp is well-defined; otherwise blend weights `sin((1 - t) * theta_half)` and `sin(t * theta_half)` via `Angle::sin` and normalize.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed && cargo clippy -p fixed --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/fixed/src/quat_interp.rs crates/fixed/src/lib.rs crates/fixed/tests/quat_interp.rs crates/fixed/tests/suite/main.rs
git commit -m "[D3-4] Add shortest-arc QuatFx nlerp, slerp, and angle_between"
```

---

### Task 5: `Affine3` Saturating 3D Transforms (`[D3-5]`)

**Files:**
- Create: `crates/fixed/src/affine3.rs`
- Modify: `crates/fixed/src/lib.rs`
- Test: `crates/fixed/tests/affine3.rs`, `crates/fixed/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Fx`, `Sat`, `Vec3Fx`, `QuatFx`
- Produces:
  - `pub struct Affine3 { pub cols: [Vec3Fx; 3], pub translation: Vec3Fx }` (derives `Clone, Copy, Debug, PartialEq, Eq, Hash`)
  - `Affine3::{IDENTITY, from_trs, from_trs_c, then, then_c, apply, apply_c, apply_vector, apply_vector_c, det_raw(self) -> i128, inverse, inverse_c}`

- [ ] **Step 1: Write the failing test in `crates/fixed/tests/affine3.rs` and register `mod affine3` in `crates/fixed/tests/suite/main.rs`**

```rust
use fixed::{Affine3, Angle, Fx, QuatFx, Sat, Vec3Fx};

#[test]
fn affine3_trs_composition_and_inverse_roundtrip() {
    let parent = Affine3::from_trs(
        Vec3Fx::new(Fx::from_int(10), Fx::from_int(2), Fx::from_int(-4)),
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
        Vec3Fx::splat(Fx::from_int(2)),
    );
    let child = Affine3::from_trs(
        Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::from_int(-3)),
        QuatFx::IDENTITY,
        Vec3Fx::ONE,
    );
    let world = parent.then(child);
    let p = Vec3Fx::new(Fx::ratio(3, 2), Fx::from_int(4), Fx::from_int(-1));
    assert_eq!(world.apply(p), parent.apply(child.apply(p)));
    let inv = parent.inverse().expect("invertible");
    let back = inv.apply(parent.apply(p));
    assert!((back.x.raw() - p.x.raw()).abs() <= 8);
    assert!((back.y.raw() - p.y.raw()).abs() <= 8);
    assert!((back.z.raw() - p.z.raw()).abs() <= 8);
}

#[test]
fn affine3_singular_returns_none_and_overflow_saturates() {
    let flat = Affine3::from_trs(Vec3Fx::ZERO, QuatFx::IDENTITY, Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ONE));
    assert!(flat.inverse().is_none());
    let mut sat = Sat::default();
    let huge = Affine3::from_trs(Vec3Fx::ZERO, QuatFx::IDENTITY, Vec3Fx::splat(Fx::from_int(1000)));
    let _ = huge.then_c(huge, &mut sat);
    assert!(sat.0 > 0);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed --test fixed_tests -- affine3::`
Expected: FAIL to compile (`Affine3` missing).

- [ ] **Step 3: Implement `Affine3`**

Mirror `crates/fixed/src/affine.rs` in 3D: `from_trs_c` rotates scaled basis axes `(scale.x, 0, 0)`, `(0, scale.y, 0)`, `(0, 0, scale.z)` by `rotation`; `then_c` multiplies 3x3 columns in `i128` (`(a*x + b*y + c*z) >> 16`) and narrows via `sat.narrow_wide`; `det_raw` computes the exact Q48.48 cofactor determinant in `i128` (`col0 . (col1 x col2)` in raw `i128`); `inverse_c` returns `None` when `det_raw == 0` and divides cofactor adjugate entries shifted by `32` via `floor_div(adj << 32, det_raw)` narrowed with `sat.narrow_wide`.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed && cargo clippy -p fixed --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/fixed/src/affine3.rs crates/fixed/src/lib.rs crates/fixed/tests/affine3.rs crates/fixed/tests/suite/main.rs
git commit -m "[D3-5] Add saturating Affine3 3D transforms and inverse"
```

---

### Task 6: `Aabb3`, `Ray3`, `Plane3`, and `Frustum3` (`[D3-6]`)

**Files:**
- Create: `crates/fixed/src/spatial3.rs`
- Modify: `crates/fixed/src/lib.rs`
- Test: `crates/fixed/tests/spatial3.rs`, `crates/fixed/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Fx`, `Vec3Fx`, `QuatFx`, `Angle`
- Produces:
  - `pub struct Aabb3 { pub min: Vec3Fx, pub max: Vec3Fx }` (`from_points`, `from_center_half_extents`, `center`, `half_extents`, `contains`, `overlaps`, `signed_clearance(self, support: Aabb3, axis: usize) -> Fx`, `union`, `transformed_bounds(Affine3) -> Aabb3`)
  - `pub struct Ray3 { pub origin: Vec3Fx, pub dir_q30: [i32; 3], pub max_dist: Fx }` and `pub struct RayHit3 { pub toi: Fx, pub point: Vec3Fx, pub normal: Vec3Fx }` (`Ray3::new(origin: Vec3Fx, dir: Vec3Fx, max_dist: Fx) -> Option<Ray3>`, `Ray3::intersect_aabb(self, box3: Aabb3) -> Option<RayHit3>`)
  - `pub struct Plane3 { pub normal_q30: [i32; 3], pub dist: Fx }` (`signed_distance(Vec3Fx) -> Fx`)
  - `pub struct Frustum3 { pub planes: [Plane3; 6] }` (`from_perspective(orientation: QuatFx, fov_y: Angle, aspect: Fx, near: Fx, far: Fx) -> Frustum3`, `from_orthographic(orientation: QuatFx, half_w: Fx, half_h: Fx, near: Fx, far: Fx) -> Frustum3`, `intersects_aabb(self, camera_rel_box: Aabb3) -> bool`)

- [ ] **Step 1: Write the failing test in `crates/fixed/tests/spatial3.rs` and register `mod spatial3` in `crates/fixed/tests/suite/main.rs`**

```rust
use fixed::{Aabb3, Angle, Frustum3, Fx, QuatFx, Ray3, Vec3Fx};

#[test]
fn ray3_hits_aabb_with_exact_face_normal_and_misses_behind() {
    let target = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-5)),
        Vec3Fx::ONE,
    );
    let ray = Ray3::new(Vec3Fx::ZERO, Vec3Fx::NEG_Z, Fx::from_int(20)).unwrap();
    let hit = ray.intersect_aabb(target).expect("front face hit");
    assert_eq!(hit.toi, Fx::from_int(4));
    assert_eq!(hit.normal, Vec3Fx::Z);
    let short = Ray3::new(Vec3Fx::ZERO, Vec3Fx::NEG_Z, Fx::from_int(3)).unwrap();
    assert!(short.intersect_aabb(target).is_none());
}

#[test]
fn frustum3_culls_boxes_outside_fov_and_near_far() {
    let f = Frustum3::from_perspective(
        QuatFx::IDENTITY,
        Angle::from_degrees(90),
        Fx::ONE,
        Fx::ONE,
        Fx::from_int(50),
    );
    let inside = Aabb3::from_center_half_extents(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)), Vec3Fx::ONE);
    let behind = Aabb3::from_center_half_extents(Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(5)), Vec3Fx::ONE);
    let far_left = Aabb3::from_center_half_extents(Vec3Fx::new(Fx::from_int(-25), Fx::ZERO, Fx::from_int(-10)), Vec3Fx::ONE);
    assert!(f.intersects_aabb(inside));
    assert!(!f.intersects_aabb(behind));
    assert!(!f.intersects_aabb(far_left));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed --test fixed_tests -- spatial3::`
Expected: FAIL to compile (`Aabb3`, `Ray3`, `Frustum3` missing).

- [ ] **Step 3: Implement `Aabb3`, `Ray3`, `Plane3`, and `Frustum3`**

Use exact `i128` slab interval cross-multiplication (`(slab - origin) << 30` divided by `dir_q30[axis]`, handling `dir_q30[axis] == 0` by checking `origin` inside `[min, max]`) so zero floats are used. Build `Frustum3` planes pointing inward (near, far, left, right, bottom, top) in camera-relative space (`eye = ZERO`), testing each plane's positive P-vertex against `signed_distance >= 0`.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed && cargo clippy -p fixed --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/fixed/src/spatial3.rs crates/fixed/src/lib.rs crates/fixed/tests/spatial3.rs crates/fixed/tests/suite/main.rs
git commit -m "[D3-6] Add Aabb3, Ray3, Plane3, and Frustum3 spatial primitives"
```

---

### Task 7: Pure-Integer IEEE-754 Binary32 Decoder (`[D3-7]`)

**Files:**
- Create: `crates/fixed/src/ieee754.rs`
- Modify: `crates/fixed/src/lib.rs`
- Test: `crates/fixed/tests/ieee754.rs`, `crates/fixed/tests/suite/main.rs`

**Interfaces:**
- Consumes: `Fx`, `QuatFx`, `Vec3Fx`
- Produces:
  - `pub enum Ieee754Error { Nan, Infinite, OutOfRange }` (implements `Display`, `Error`, `Clone, Copy, Debug, PartialEq, Eq`)
  - `pub fn ieee754_u32_to_fx(bits: u32) -> Result<Fx, Ieee754Error>` (round-to-nearest, ties-to-even into Q16.16)
  - `pub fn ieee754_u32_to_q30(bits: u32) -> Result<i32, Ieee754Error>` (round-to-nearest, ties-to-even into Q2.30 `[-2.0, 2.0)`)
  - `pub fn ieee754_le_vec3(bytes: [u8; 12]) -> Result<Vec3Fx, Ieee754Error>`
  - `pub fn ieee754_le_quat(bytes: [u8; 16]) -> Result<QuatFx, Ieee754Error>` (glTF `[x, y, z, w]` byte order, normalized via `QuatFx::from_q30_normalized`)

- [ ] **Step 1: Write the failing test in `crates/fixed/tests/ieee754.rs` and register `mod ieee754` in `crates/fixed/tests/suite/main.rs`**

```rust
use fixed::{Fx, Ieee754Error, QuatFx, ieee754_le_quat, ieee754_u32_to_fx};

#[test]
fn ieee754_decodes_known_bit_patterns_without_floats() {
    assert_eq!(ieee754_u32_to_fx(0x0000_0000), Ok(Fx::ZERO));
    assert_eq!(ieee754_u32_to_fx(0x8000_0000), Ok(Fx::ZERO)); // -0.0
    assert_eq!(ieee754_u32_to_fx(0x3F80_0000), Ok(Fx::ONE)); // 1.0
    assert_eq!(ieee754_u32_to_fx(0xC148_0000), Ok(Fx::ratio(-25, 2))); // -12.5
}

#[test]
fn ieee754_rejects_non_finite_and_rounds_ties_to_even() {
    assert_eq!(ieee754_u32_to_fx(0x7F80_0000), Err(Ieee754Error::Infinite));
    assert_eq!(ieee754_u32_to_fx(0xFF80_0000), Err(Ieee754Error::Infinite));
    assert_eq!(ieee754_u32_to_fx(0x7FC0_0000), Err(Ieee754Error::Nan));
    assert_eq!(ieee754_u32_to_fx(0x4700_0000), Err(Ieee754Error::OutOfRange)); // 32768.0
    // 0.5 ulp of Q16.16 = 2^-17 = 0x3700_0000 -> rounds to even 0; 1.5 ulp = 3 * 2^-17 = 0x3740_0000 -> rounds to even 2.
    assert_eq!(ieee754_u32_to_fx(0x3700_0000), Ok(Fx(0)));
    assert_eq!(ieee754_u32_to_fx(0x3740_0000), Ok(Fx(2)));
    let mut id_bytes = [0u8; 16];
    id_bytes[12..16].copy_from_slice(&0x3F80_0000u32.to_le_bytes());
    assert_eq!(ieee754_le_quat(id_bytes), Ok(QuatFx::IDENTITY));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed --test fixed_tests -- ieee754::`
Expected: FAIL to compile (`ieee754_u32_to_fx` missing).

- [ ] **Step 3: Implement `crates/fixed/src/ieee754.rs`**

Extract `sign = bits >> 31`, `exp = ((bits >> 23) & 0xFF) as i32`, `frac = bits & 0x7F_FFFF`. When `exp == 0xFF`, return `Infinite` if `frac == 0` else `Nan`. When `exp == 0`, significand is `frac` at binary exponent `-126 - 23`; otherwise `(1 << 23) | frac` at binary exponent `(exp - 127) - 23`. To scale to `frac_bits` (`16` for `Fx`, `30` for `Q30`), compute `shift = binary_exp + frac_bits`. If `shift >= 0`, reject `OutOfRange` when `shift > 31` or `(sig as u64) << shift` exceeds signed `i32` bounds; if `shift < 0`, shift right with sticky remainder bit and round-to-nearest ties-to-even, then apply `sign` and check `i32::MIN..=i32::MAX`. Verify zero float tokens exist across `crates/fixed`.

- [ ] **Step 4: Run full Track 1 verification**

Run: `CARGO_INCREMENTAL=0 LINTERNA_NO_DEVICES=1 cargo test -p fixed -p geom && cargo clippy -p fixed --all-targets -- -D warnings && cargo fmt --all --check`
Expected: All `fixed` and `geom` unit, integration, and doc tests PASS; zero clippy or fmt issues.

- [ ] **Step 5: Commit**

```bash
git add crates/fixed/src/ieee754.rs crates/fixed/src/lib.rs crates/fixed/tests/ieee754.rs crates/fixed/tests/suite/main.rs
git commit -m "[D3-7] Add float-free IEEE-754 binary32 to fixed-point decoders"
```

---

### Task 8: Pre-Register All Six 3D Simulation Crates in `FLOAT_FREE_CRATES` (`[D3-G]`)

**Files:**
- Modify: `xtask/src/gate/checks/static_checks.rs`
- Test: `xtask/tests/gate_3d_sim_crates_are_float_free.rs`, `xtask/tests/suite/main.rs`

**Interfaces:**
- Consumes: `FLOAT_FREE_CRATES` and `float_failures` in `xtask/src/gate/checks/static_checks.rs`
- Produces: `"scene3d"`, `"assets3d"`, `"geom3d"`, `"physics3d"`, `"skel3d"`, and `"nav3d"` added to `FLOAT_FREE_CRATES` (17 entries total), followed by a one-line `GATE_EPOCH` bump after merging to `develop` (`PROCESS.md` 6.1h) so Tracks 3 to 7 need no mid-track `GATE_EPOCH` pauses

- [ ] **Step 1: Write failing test `xtask/tests/gate_3d_sim_crates_are_float_free.rs` and append `mod gate_3d_sim_crates_are_float_free` to `xtask/tests/suite/main.rs`**

```rust
mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::float_failures;

#[test]
fn all_six_3d_simulation_crates_are_scanned_for_floats() {
    let repo = TempRepo::new();
    let crates = ["scene3d", "assets3d", "geom3d", "physics3d", "skel3d", "nav3d"];
    let bad: Vec<(String, &'static str)> = crates
        .iter()
        .map(|c| (format!("crates/{c}/src/lib.rs"), "pub fn leak() -> f32 { 0.5 }\n"))
        .collect();
    let refs: Vec<(&str, &str)> = bad.iter().map(|(p, s)| (p.as_str(), *s)).collect();
    repo.commit(&refs);
    let floats = float_failures(&repo.path);
    for (path, _) in &bad {
        assert!(
            floats.iter().any(|f| f.starts_with(&format!("{path}:1:"))),
            "{path} not flagged: {floats:?}"
        );
    }
    let clean: Vec<(String, &'static str)> = crates
        .iter()
        .map(|c| (format!("crates/{c}/src/lib.rs"), "pub fn ok() -> i64 { 2 }\n"))
        .collect();
    let clean_refs: Vec<(&str, &str)> = clean.iter().map(|(p, s)| (p.as_str(), *s)).collect();
    repo.commit(&clean_refs);
    assert_eq!(float_failures(&repo.path), Vec::<String>::new());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p xtask --test xtask_tests -- gate_3d_sim_crates_are_float_free::`
Expected: FAIL (`scene3d` through `nav3d` are not in `FLOAT_FREE_CRATES`).

- [ ] **Step 3: Add the six crate names to `FLOAT_FREE_CRATES` in `xtask/src/gate/checks/static_checks.rs`**

Update `const FLOAT_FREE_CRATES: [&str; 17]` to append `"scene3d"`, `"assets3d"`, `"geom3d"`, `"physics3d"`, `"skel3d"`, and `"nav3d"`.

- [ ] **Step 4: Run `xtask` gate tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p xtask --test xtask_tests -- gate_3d_sim_crates_are_float_free:: && cargo clippy -p xtask --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit (then merge to `develop` and bump `GATE_EPOCH` in `xtask/src/gate/remote.rs`)**

```bash
git add xtask/src/gate/checks/static_checks.rs xtask/tests/gate_3d_sim_crates_are_float_free.rs xtask/tests/suite/main.rs
git commit -m "[D3-G] Pre-register 3D simulation crates in FLOAT_FREE_CRATES"
```
