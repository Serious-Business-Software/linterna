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
- Near-parallel and 180-degree 3D rotations in `QuatFx::slerp`: `cos_half_q30` near `1 << 30` delegates to `nlerp` to avoid `0 / 0`, `cos_half_q30 == 0` (`theta_half == Angle::QUARTER_TURN`, a 180-degree 3D rotation around `to`'s axis) interpolates along `to`'s exact great circle on `S^3` without substituting an arbitrary perpendicular axis, and opposite vectors in `QuatFx::look_rotation` (`forward = +Z, up = +Y`) choose a deterministic orthogonal axis without returning zero; pinned in Tasks 3 and 4 (`look_rotation_handles_parallel_up_and_opposite_forward`, `quat_slerp_handles_collinear_and_antipodal_inputs`).
- IEEE-754 negative zero (`0x8000_0000`), tiny subnormals (`0x0000_0001`), `-32768.0` (`0xC700_0000` -> `Fx(i32::MIN)`), `NaN`, `+-Inf`, and ties-to-even midpoint rounding (`0x3700_0000` = `2^-17` = 0.5 Q16.16 ulp, `0x37C0_0000` = `3 * 2^-17` = 1.5 Q16.16 ulp): must never panic on wide right shifts, silently saturate `NaN`/`Inf`, or bias midpoint rounding; pinned in Task 7 (`ieee754_rejects_non_finite_and_rounds_ties_to_even`).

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

Use `x.isqrt() as u64` in `sqrt.rs` (Rust 1.95 std integer `isqrt`). Compute `length_sq_raw` as `u128` sum of `(c.0 as i128).unsigned_abs().pow(2)` so `Fx(i32::MIN)` never overflows, and compute `length(self) -> Fx` as `Fx(self.length_raw().min(i32::MAX as u64) as i32)`. Compute `dot_wide(self, o: Vec3Fx) -> i128` as the exact 3-term `i128` sum of `(a_i.0 as i128) * (b_i.0 as i128)` (3 products near `2^62` exceed `i64::MAX`), and `dot(self, o: Vec3Fx) -> Fx` as `Fx((self.dot_wide(o) >> 16) as i32)`. Compute `cross_c` in `i128` (`(ay * bz - az * by) >> 16`) narrowed through `sat.narrow_wide`. Add `+`, `-`, `Neg`, and `Mul<Fx>` in `operators.rs`. Keep total added source lines under 160.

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
- Modify: `crates/fixed/src/world.rs`, `crates/fixed/src/operators.rs`, `crates/fixed/src/lib.rs`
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

For `WorldPos::to_3d(self, elevation)`: rebase `self` first, compute exact 2D `z = -y` in `i64` (`raw_z = -((i64::from(rebased.chunk[1]) << 26) + i64::from(rebased.local[1].0))`), set `chunk = [rebased.chunk[0], 0, (raw_z >> 26) as i32]` and `local = [rebased.local[0], elevation, Fx((raw_z as i32) & CHUNK_MASK)]`, and call `.rebase()` on the `WorldPos3` so multi-chunk `|elevation| >= 1024` also rebases `Y` into canonical `0..1024` local units. Compute `delta_raw` as `(i64::from(other.chunk[i]) - i64::from(self.chunk[i])) * (1i64 << 26) + (i64::from(other.local[i].0) - i64::from(self.local[i].0))`. Implement `Add<Vec3Fx>`, `AddAssign<Vec3Fx>`, `Sub<Vec3Fx>`, `SubAssign<Vec3Fx>`, and `Sub<WorldPos3> (Output = Vec3Fx)` for `WorldPos3` in `operators.rs` matching `WorldPos`.

- [ ] **Step 4: Run tests and clippy**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed && cargo clippy -p fixed --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/fixed/src/world3.rs crates/fixed/src/world.rs crates/fixed/src/operators.rs crates/fixed/src/lib.rs crates/fixed/tests/world3.rs crates/fixed/tests/suite/main.rs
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
  - Constructors `from_q30_normalized(x: i32, y: i32, z: i32, w: i32) -> QuatFx`, `from_q30_exact([i32; 4]) -> Option<QuatFx>` (the components unchanged when they are already canonical and within `1 << 40` of unit norm in Q4.60 (about one part in a million, well above the rounding of any `QuatFx` operation), else `None`; saved states load through it so a checkpoint never shifts by a rounding), `from_axis_angle(axis: Vec3Fx, angle: Angle) -> QuatFx`, `from_yaw_pitch_roll(yaw: Angle, pitch: Angle, roll: Angle) -> QuatFx`, `look_rotation(forward: Vec3Fx, up: Vec3Fx) -> QuatFx`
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
    let turned = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(37));
    assert_eq!(QuatFx::from_q30_exact(turned.components_q30()), Some(turned));
    assert_eq!(QuatFx::from_q30_exact([0, 0, 0, -QuatFx::ONE_Q30]), None);
    assert_eq!(QuatFx::from_q30_exact([0, 0, 0, 0]), None);
    assert!(half_x_pos.x_q30() > 0);
    // Small unscaled components must pre-shift before isqrt_u128 so unit norm holds within 2 Q30 ulps.
    let small = QuatFx::from_q30_normalized(1, 1, 0, 0);
    let norm_sq: i128 = small.components_q30().into_iter().map(|c| i128::from(c).pow(2)).sum();
    assert!((norm_sq - (1i128 << 60)).abs() <= (1i128 << 32));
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

Pin the canonical hemisphere rule in `from_q30_wide(x: i128, y: i128, z: i128, w: i128)`: find `peak = x.unsigned_abs().max(y.unsigned_abs()).max(z.unsigned_abs()).max(w.unsigned_abs())`; if `peak == 0`, return `IDENTITY`; shift all four components left or right so `peak` lies in `[1 << 59, 1 << 60)` before computing `len = isqrt_u128(sx^2 + sy^2 + sz^2 + sw^2)` (preserving 60 bits of `isqrt_u128` precision even on small inputs like `(1, 1, 0, 0)`), then divide `((sc << 30) / len)` with symmetric nearest rounding; if `(w < 0) || (w == 0 && (x < 0 || (x == 0 && (y < 0 || (y == 0 && z < 0)))))`, negate all four components. Implement `from_axis_angle` using half-angle `Angle(angle.0 >> 1)` (choosing the canonical hemisphere automatically). Implement `look_rotation(forward, up)` orthonormalizing `f = forward.normalize_or_zero()` (defaulting to `NEG_Z` if zero), falling back from `up` to `Vec3Fx::Z` (or `Vec3Fx::X`) when `|f x up|` is near zero, building orthonormal columns `[right, true_up, -f]`, and extracting `QuatFx` via Shepperd's largest-trace branch in `i128`.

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
    // Rounded unit quaternion whose sum of squares exceeds 1 << 60 by 18_184_274 must not underflow 1 << 60 - dot^2.
    let over_unit = QuatFx::from_q30_normalized(759_250_125, 759_250_125, 0, 0);
    assert_eq!(over_unit.angle_between(over_unit), Angle::ZERO);
    assert_eq!(over_unit.slerp(over_unit, Fx::ratio(1, 2)), over_unit);
    // 180-degree 3D rotations (cos_half_q30 == 0, theta_half == 90deg on S^3) must preserve the exact rotation axis of `to`.
    for axis in [Vec3Fx::Y, Vec3Fx::Z] {
        let half = QuatFx::from_axis_angle(axis, Angle::HALF_TURN);
        let mid = QuatFx::IDENTITY.slerp(half, Fx::ratio(1, 2));
        let expected_quarter = QuatFx::from_axis_angle(axis, Angle::QUARTER_TURN);
        assert!(mid.angle_between(expected_quarter).to_degrees_fx() <= Fx::ratio(1, 50));
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed --test fixed_tests -- quat_interp::`
Expected: FAIL to compile (`slerp`, `nlerp`, `angle_between` missing).

- [ ] **Step 3: Implement `nlerp`, `slerp`, and `angle_between`**

Clamp `t` to `0..=Fx::ONE`. Compute raw Q4.60 `dot_q60: i128 = sum(a_i as i128 * b_i as i128)`; if `dot_q60 < 0`, negate `to`'s raw `[i32; 4]` components for shortest-arc blending (so antipodal `-self` becomes `+self` with `cos_half_q30 == 1 << 30`, while a 180-degree 3D rotation around a specific axis has `cos_half_q30 == 0`, `theta_half == Angle::QUARTER_TURN`, and `sin(theta_half) == Fx::ONE`). Clamp `abs_dot_q60 = dot_q60.abs().min(1i128 << 60)` so rounded unit norms slightly above `1 << 60` never underflow, derive `cos_half_q30 = ((abs_dot_q60 + (1 << 29)) >> 30).min(1 << 30) as i32`, and compute `sin_half_q30 = isqrt_u128((1u128 << 60).saturating_sub((cos_half_q30 as u128).pow(2))) as i32`. When `cos_half_q30 > (1 << 30) - (1 << 18)` (within ~0.09 degrees), delegate to `nlerp`; otherwise compute `theta_half = Angle::atan2(Fx(sin_half_q30), Fx(cos_half_q30))` (non-singular across `theta_half in (0, Angle::QUARTER_TURN]`, preserving `to`'s exact rotation axis even when `cos_half_q30 == 0`), blend weights `sin((1 - t) * theta_half)` and `sin(t * theta_half)` via `Angle::sin`, and normalize via `from_q30_wide`.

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
  - `pub fn ieee754_u32_to_micros(bits: u32) -> Result<u64, Ieee754Error>` (seconds to whole microseconds, computed exactly from significand and exponent in `u128`, ties to even; negative values are `OutOfRange`). Keyframe times use this, because Q16.16 seconds only resolve about 15 microseconds
  - `pub fn ieee754_le_vec3(bytes: [u8; 12]) -> Result<Vec3Fx, Ieee754Error>`
  - `pub fn ieee754_le_quat(bytes: [u8; 16]) -> Result<QuatFx, Ieee754Error>` (glTF `[x, y, z, w]` byte order, normalized via `QuatFx::from_q30_normalized`)

- [ ] **Step 1: Write the failing test in `crates/fixed/tests/ieee754.rs` and register `mod ieee754` in `crates/fixed/tests/suite/main.rs`**

```rust
use fixed::{Fx, Ieee754Error, QuatFx, ieee754_le_quat, ieee754_u32_to_fx, ieee754_u32_to_micros};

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
    assert_eq!(ieee754_u32_to_fx(0x4700_0000), Err(Ieee754Error::OutOfRange)); // +32768.0
    assert_eq!(ieee754_u32_to_fx(0xC700_0000), Ok(Fx(i32::MIN))); // -32768.0 fits in Q16.16
    assert_eq!(ieee754_u32_to_fx(0x0000_0001), Ok(Fx(0))); // smallest positive subnormal (2^-149) must not shift-panic
    // 0.5 ulp of Q16.16 = 2^-17 = 0x3700_0000 -> rounds to even 0; 0.75 ulp = 0x3740_0000 -> 1; 1.5 ulp = 3 * 2^-17 = 0x37C0_0000 -> rounds to even 2.
    assert_eq!(ieee754_u32_to_fx(0x3700_0000), Ok(Fx(0)));
    assert_eq!(ieee754_u32_to_fx(0x3740_0000), Ok(Fx(1)));
    assert_eq!(ieee754_u32_to_fx(0x37C0_0000), Ok(Fx(2)));
    assert_eq!(ieee754_u32_to_micros(0x3F00_0000), Ok(500_000)); // 0.5 s
    assert_eq!(ieee754_u32_to_micros(0x3DCC_CCCD), Ok(100_000)); // the nearest f32 to 0.1 s
    assert_eq!(ieee754_u32_to_micros(0xBF80_0000), Err(Ieee754Error::OutOfRange));
    let mut id_bytes = [0u8; 16];
    id_bytes[12..16].copy_from_slice(&0x3F80_0000u32.to_le_bytes());
    assert_eq!(ieee754_le_quat(id_bytes), Ok(QuatFx::IDENTITY));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p fixed --test fixed_tests -- ieee754::`
Expected: FAIL to compile (`ieee754_u32_to_fx` missing).

- [ ] **Step 3: Implement `crates/fixed/src/ieee754.rs`**

Extract `sign = bits >> 31`, `exp = ((bits >> 23) & 0xFF) as i32`, `frac = bits & 0x7F_FFFF`. When `exp == 0xFF`, return `Infinite` if `frac == 0` else `Nan`; when `exp == 0 && frac == 0`, return `Ok(0)`. When `exp == 0`, significand is `frac as u64` at `binary_exp = -126 - 23`; otherwise `((1 << 23) | frac) as u64` at `binary_exp = (exp - 127) - 23`. For target `frac_bits` (`16` for `Fx`, `30` for `Q30`), let `shift = binary_exp + frac_bits` and `max_mag: u64 = if sign == 0 { i32::MAX as u64 } else { 1u64 << 31 }`. If `shift >= 0`, reject `OutOfRange` when `shift > 31` or `(sig << shift) > max_mag`, else magnitude is `sig << shift`. If `shift < 0`, let `r = (-shift) as u32`; when `r > 25`, magnitude rounds directly to `0` without shifting; otherwise compute `q = sig >> r`, `half = 1u64 << (r - 1)`, `rem = sig & ((1u64 << r) - 1)`, round up by 1 when `rem > half || (rem == half && (q & 1) == 1)`, and reject `OutOfRange` if rounded magnitude exceeds `max_mag`. Negate accurately when `sign == 1` (`1u64 << 31` -> `i32::MIN`). Verify zero float tokens exist across `crates/fixed`.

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

- [ ] **Step 5: Commit**

```bash
git add xtask/src/gate/checks/static_checks.rs xtask/tests/gate_3d_sim_crates_are_float_free.rs xtask/tests/suite/main.rs
git commit -m "[D3-G] Pre-register 3D simulation crates in FLOAT_FREE_CRATES"
```

---

### Task 9: Advance `GATE_EPOCH` Past `[D3-G]` (`[D3-G2]`)

**Files:**
- Modify: `xtask/src/gate/remote.rs`
- Test: `xtask/tests/gate_epoch_d3_sim_crates.rs`, `xtask/tests/suite/main.rs`

**Interfaces:**
- Consumes: Merged `develop` commit SHA `<D3_G_SHA>` of Task 8 (`[D3-G]`)
- Produces: `pub const GATE_EPOCH: &str = "<D3_G_SHA>";` in `xtask/src/gate/remote.rs` so remote `gogate` judges enforce the 17-entry `FLOAT_FREE_CRATES` list on all subsequent branches (`PROCESS.md` 6.1h)

- [ ] **Step 1: After `[D3-G]` is fast-forwarded to `develop`, write failing test `xtask/tests/gate_epoch_d3_sim_crates.rs` and append `mod gate_epoch_d3_sim_crates` to `xtask/tests/suite/main.rs`**

```rust
use std::path::Path;
use std::process::Command;
use xtask::gate::remote::GATE_EPOCH;

#[test]
fn gate_epoch_includes_d3_float_free_registration() {
    // Replace with the exact 40-hex merged SHA of [D3-G] on develop:
    const D3_G_MERGE_SHA: &str = "<D3_G_SHA>";
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut cmd = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(&k);
        }
    }
    let ancestor = cmd
        .arg("-C")
        .arg(root)
        .args(["merge-base", "--is-ancestor", D3_G_MERGE_SHA, GATE_EPOCH])
        .output()
        .unwrap();
    assert!(
        ancestor.status.success(),
        "D3-G ({D3_G_MERGE_SHA}) must be an ancestor of GATE_EPOCH ({GATE_EPOCH})"
    );
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `CARGO_INCREMENTAL=0 cargo test -p xtask --test xtask_tests -- gate_epoch_d3_sim_crates::`
Expected: FAIL (`GATE_EPOCH` still points to the pre-`D3-G` epoch).

- [ ] **Step 3: Update `GATE_EPOCH` in `xtask/src/gate/remote.rs` to `<D3_G_SHA>`**

- [ ] **Step 4: Run `xtask` tests and canary gate**

Run: `CARGO_INCREMENTAL=0 cargo test -p xtask && cargo clippy -p xtask --all-targets -- -D warnings`
Expected: PASS; remote gate canary passes.

- [ ] **Step 5: Commit**

```bash
git add xtask/src/gate/remote.rs xtask/tests/gate_epoch_d3_sim_crates.rs xtask/tests/suite/main.rs
git commit -m "[D3-G2] Advance GATE_EPOCH to D3-G float-free crate list"
```
