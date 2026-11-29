# Foundation Plan 1: deterministic CPU simulation and the merge gate

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the integer math crate, the deterministic CPU horde simulation (single and multithreaded), replay and seek, and the `cargo xtask gate` merge gate that every later change must pass.

**Architecture:** A Cargo workspace. `fixed` holds Q16.16 integer math with WGSL-exact semantics, hashing and chunked coordinates. `sim` holds scenarios, structure-of-arrays world state and the tick (bin, sort, ranges, steer, integrate, interact, hash) behind a `Simulator` trait. `replay` records and verifies runs. `xtask` is the gate. The gate is built early (Tasks 6 to 9) so every simulation task after it is gated.

**Tech Stack:** Rust 1.95.0 stable, edition 2024, `serde`, `serde_json`, `schemars`, `rayon`, `clap`, `anyhow`, `thiserror`, dev-only `proptest`. Nightly only for `cargo-fuzz` (Task 20).

**Spec:** `docs/superpowers/specs/2026-11-29-horde-foundation-design.md`. Read it first; this plan argues from it.

**Scope:** This is plan 1 of 5 for the milestone. Later plans, written after this one lands: (2) GPU simulation with WGSL twins and gate check 7, (3) renderer, windowed runner and frame measurement, (4) observation, the `api` command set, CLI and MCP server, (5) the full scorecard, baseline and results note.

## Global Constraints

- Stable Rust only for product crates; `rust-toolchain.toml` pins `1.95.0`. Edition 2024.
- Every crate root starts with `#![forbid(unsafe_code)]`.
- No `f32`, `f64` or float literals in `crates/fixed/src` or `crates/sim/src`.
- Approved dependencies only: `wgpu`, `winit`, `pollster`, `bytemuck`, `rayon`, `serde`, `serde_json`, `schemars`, `png`, `clap`, `thiserror`, `anyhow`, `tracing`, `tracing-subscriber`; dev-only `proptest`. `fixed` has no dependencies. Anything else: stop and ask the owner.
- Q16.16 in `i32`: `Fx::ONE` is raw `65536`. Chunk size 1024 world units (`CHUNK_SHIFT = 26` in raw units).
- All arithmetic on simulation state goes through `fixed` helpers with WGSL semantics: wrapping add, sub and mul; division truncating toward zero; division by zero returns the dividend; shift amounts masked to the bit width; no saturating arithmetic in accumulation.
- Tests live in `crates/<crate>/tests/*.rs` (integration tests), never in `#[cfg(test)]` modules, so the gate's red-then-green check can find them.
- Commit messages: `[F-NN] <imperative summary>`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Writing style everywhere: no em dashes, no emojis, no hard-wrapped paragraphs.
- Never kill the terminal; stop only PIDs you recorded from `$!`.
- Branching: create `horde-foundation` from `develop` once (Task 1). Each task is a branch `step/F-NN-<short-name>` off the current `horde-foundation` tip, fast-forwarded into `horde-foundation` when done (from Task 10 on, only after `GATE: PASS (step tier)`).
- A step changes at most 300 lines of non-test source (`crates/*/src/**`, `xtask/src/**`, `*.wgsl`).

## Review Focus

1. Negative coordinates: an entity at local x slightly below 0 must re-base into the chunk to the left with a positive local position (floor, not truncation). Pinned in Task 5.
2. Malformed scenario files (wrong types, unknown fields, out-of-range values, decimal strings like `"99999.5"` or `"1e3"`) must return a structured error naming the field path, never panic. Pinned in Task 10 and fuzzed in Task 20.
3. The whole horde in one grid cell (`clump`) must still give each entity at most K neighbors and the same hash on every thread count. Pinned in Task 14.
4. Every enemy dead at once, and capacity 1, must tick, sort and hash without panicking or dividing by zero. Pinned in Task 15.
5. Odd thread counts (1, 3, 14, and more threads than entities) must give identical hashes. Pinned in Task 16.

---

### Task 1: Workspace skeleton and WGSL-exact integer operations

**Files:**
- Create: `Cargo.toml` (workspace, `resolver = "3"`, members `crates/*`, `xtask`), `rust-toolchain.toml`, `.gitignore` (`/target`), `clippy.toml` (empty is fine), `.cargo/config.toml` (alias `xtask = "run -p xtask --"`)
- Create: `crates/fixed/Cargo.toml`, `crates/fixed/src/lib.rs`, `crates/fixed/src/ops.rs`
- Create: `docs/LOG.md` (heading and the entry template from spec Section 6.1 item 2), `docs/PROCESS.md` (spec Sections 6.1 to 6.1d copied as the working rules)
- Test: `crates/fixed/tests/ops.rs`

**Interfaces:**
- Produces: module `fixed::ops` with `pub const fn add(a: i32, b: i32) -> i32`, `sub`, `mul` (wrapping), `pub const fn div(a: i32, b: i32) -> i32`, `pub const fn rem(a: i32, b: i32) -> i32`, `pub const fn shl(a: i32, s: u32) -> i32`, `pub const fn shr(a: i32, s: u32) -> i32` (arithmetic), and `pub const fn shr_u(a: u32, s: u32) -> u32`.

- [ ] **Step 1: Create `horde-foundation` from `develop`, then the step branch `step/F-01-workspace`.**
- [ ] **Step 2: Write the failing test** `crates/fixed/tests/ops.rs`:

```rust
use fixed::ops::*;
#[test] fn wrapping() { assert_eq!(add(i32::MAX, 1), i32::MIN); assert_eq!(sub(i32::MIN, 1), i32::MAX); assert_eq!(mul(i32::MAX, 2), -2); }
#[test] fn division_matches_wgsl() {
    assert_eq!(div(7, 2), 3); assert_eq!(div(-7, 2), -3);
    assert_eq!(div(5, 0), 5); assert_eq!(div(i32::MIN, -1), i32::MIN);
    assert_eq!(rem(-7, 2), -1); assert_eq!(rem(5, 0), 0); assert_eq!(rem(i32::MIN, -1), 0);
}
#[test] fn shifts_mask_amount() { assert_eq!(shl(1, 33), 2); assert_eq!(shr(-8, 1), -4); assert_eq!(shr(-8, 33), -4); assert_eq!(shr_u(0x8000_0000, 31), 1); }
```

- [ ] **Step 3: Run** `cargo test -p fixed --test ops`. Expected: compile error (no `fixed::ops`).
- [ ] **Step 4: Implement** the workspace files and `fixed::ops`. `lib.rs` is `#![forbid(unsafe_code)]` plus `pub mod ops;`. `rem` follows WGSL: zero divisor or `MIN % -1` gives `0`.
- [ ] **Step 5: Run** `cargo test -p fixed --test ops` and `cargo clippy --all-targets -- -D warnings`. Expected: all pass, no warnings.
- [ ] **Step 6: Commit** `[F-01] Add the workspace and WGSL-exact integer operations`, fast-forward `horde-foundation`.

### Task 2: The `Fx` Q16.16 type

**Files:**
- Create: `crates/fixed/src/fx.rs`; Modify: `crates/fixed/src/lib.rs` (`pub mod fx; pub use fx::{Fx, ParseFxError};`)
- Test: `crates/fixed/tests/fx.rs`

**Interfaces:**
- Consumes: `fixed::ops`.
- Produces: `#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)] pub struct Fx(pub i32);` with `pub const ONE: Fx`, `pub const ZERO: Fx`, `pub const fn from_int(i: i32) -> Fx` (wrapping shift), `pub const fn raw(self) -> i32`, `pub const fn add(self, o: Fx) -> Fx`, `sub`, `pub const fn mul(self, o: Fx) -> Fx`, `pub const fn div(self, o: Fx) -> Fx`, `pub const fn neg(self) -> Fx`, `pub fn parse(s: &str) -> Result<Fx, ParseFxError>`. `ParseFxError` is a `thiserror`-free enum (no deps in `fixed`) implementing `Display` and `std::error::Error`: `Empty`, `InvalidChar(char)`, `OutOfRange`.

- [ ] **Step 1: Write the failing test** `crates/fixed/tests/fx.rs`:

```rust
use fixed::Fx;
#[test] fn mul_floors() { assert_eq!(Fx::ONE.mul(Fx::ONE), Fx::ONE); assert_eq!(Fx(-1).mul(Fx(1)), Fx(-1)); assert_eq!(Fx::from_int(3).mul(Fx(32768)), Fx(98304)); }
#[test] fn div_truncates_and_zero_returns_dividend() {
    assert_eq!(Fx::ONE.div(Fx::from_int(2)), Fx(32768)); assert_eq!(Fx::ONE.neg().div(Fx::from_int(2)), Fx(-32768));
    assert_eq!(Fx(1).div(Fx::from_int(3)), Fx(0)); assert_eq!(Fx::from_int(5).div(Fx::ZERO), Fx::from_int(5));
}
#[test] fn parse_exact() {
    assert_eq!(Fx::parse("0.5"), Ok(Fx(32768))); assert_eq!(Fx::parse("1.25"), Ok(Fx(81920)));
    assert_eq!(Fx::parse("-1.5"), Ok(Fx(-98304))); assert_eq!(Fx::parse("3"), Ok(Fx(196608)));
    assert_eq!(Fx::parse("0.00001"), Ok(Fx(0))); assert_eq!(Fx::parse("32767.99999"), Ok(Fx(2147483647 - 655)));
}
#[test] fn parse_rejects() {
    assert!(Fx::parse("").is_err()); assert!(Fx::parse("1e3").is_err()); assert!(Fx::parse("32768").is_err());
    assert!(Fx::parse("1.").is_err()); assert!(Fx::parse(".5").is_err()); assert!(Fx::parse("--1").is_err());
}
```

- [ ] **Step 2: Run** `cargo test -p fixed --test fx`. Expected: compile error.
- [ ] **Step 3: Implement.** `mul` is `((a as i64 * b as i64) >> 16) as i32`. `div` is `b == 0 ? a : (((a as i64) << 16) / b as i64) as i32` (truncating, then wrapping). `parse` accepts `-?[0-9]+(\.[0-9]+)?`, integer part at most 32767, uses at most the first 9 fraction digits, and computes `raw = int * 65536 + (frac * 65536) / 10^digits` (integer division, toward zero), applying the sign last. Check the `32767.99999` expectation against this formula before relying on it, and correct the test value if the arithmetic gives a different exact number (record which in the LOG).
- [ ] **Step 4: Run** `cargo test -p fixed`. Expected: PASS.
- [ ] **Step 5: Commit** `[F-02] Add the Q16.16 Fx type with exact decimal parsing`.

### Task 3: Square root, `Vec2Fx`, length and normalize

**Files:**
- Create: `crates/fixed/src/vec2.rs`, `crates/fixed/src/sqrt.rs`; Modify: `lib.rs`
- Test: `crates/fixed/tests/vec2.rs`

**Interfaces:**
- Produces: `pub fn isqrt_u64(x: u64) -> u32` (floor), `impl Fx { pub fn sqrt(self) -> Fx }` (raw at or below 0 gives `Fx::ZERO`, else `Fx(isqrt_u64((raw as u64) << 16) as i32)`), `#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub struct Vec2Fx { pub x: Fx, pub y: Fx }` with `pub const ZERO`, `pub fn new(x: Fx, y: Fx)`, `add`, `sub`, `pub fn scale(self, s: Fx) -> Vec2Fx` (`Fx::mul` per component), `pub fn length_sq_raw(self) -> u64` (`x*x + y*y` on raw values as `i64`, then `as u64`), `pub fn length_raw(self) -> u32` (`isqrt_u64(length_sq_raw)`), `pub fn normalize_or_zero(self) -> Vec2Fx` (length 0 gives `ZERO`; else each component `(((c as i64) << 16) / len as i64) as i32`).

- [ ] **Step 1: Write the failing test** `crates/fixed/tests/vec2.rs`:

```rust
use fixed::{Fx, Vec2Fx, isqrt_u64};
#[test] fn isqrt() { for (x, r) in [(0u64,0u32),(1,1),(3,1),(4,2),(8589934592,92681),(u64::MAX,4294967295)] { assert_eq!(isqrt_u64(x), r); } }
#[test] fn fx_sqrt() { assert_eq!(Fx::from_int(4).sqrt(), Fx::from_int(2)); assert_eq!(Fx::from_int(2).sqrt(), Fx(92681)); assert_eq!(Fx::from_int(-4).sqrt(), Fx::ZERO); }
#[test] fn normalize() {
    let v = Vec2Fx::new(Fx::from_int(3), Fx::from_int(4));
    assert_eq!(v.length_raw(), 5 * 65536);
    assert_eq!(v.normalize_or_zero(), Vec2Fx::new(Fx(39321), Fx(52428)));
    assert_eq!(Vec2Fx::new(Fx::from_int(-3), Fx::from_int(4)).normalize_or_zero().x, Fx(-39321));
    assert_eq!(Vec2Fx::ZERO.normalize_or_zero(), Vec2Fx::ZERO);
}
proptest::proptest! {
    #[test] fn isqrt_is_floor(x: u64) { let r = isqrt_u64(x) as u128; proptest::prop_assert!(r * r <= x as u128 && (r + 1) * (r + 1) > x as u128); }
}
```

- [ ] **Step 2: Run** `cargo test -p fixed --test vec2`. Expected: compile error. (Add `proptest` under `[dev-dependencies]` of `fixed`; that does not break "no dependencies".)
- [ ] **Step 3: Implement.** `isqrt_u64` uses the bit-by-bit method (no floats, no `u64::isqrt` dependency on float paths; `u64::isqrt` from std is acceptable if it is integer-only, which it is).
- [ ] **Step 4: Run** `cargo test -p fixed`. Expected: PASS.
- [ ] **Step 5: Commit** `[F-03] Add integer square root and Vec2Fx normalize`.

### Task 4: Hashing, counter-based random numbers and `StateHash`

**Files:**
- Create: `crates/fixed/src/hash.rs`; Modify: `lib.rs`
- Test: `crates/fixed/tests/hash.rs`

**Interfaces:**
- Produces: `pub const fn mix32(x: u32) -> u32` (lowbias32: `x ^= x >> 16; x *= 0x7feb352d; x ^= x >> 15; x *= 0x846ca68b; x ^= x >> 16`, wrapping), `pub const fn rand(seed: u32, tick: u32, id: u32, stream: u32) -> u32` (`h = mix32(seed ^ 0x9E3779B9); h = mix32(h ^ tick); h = mix32(h ^ id); mix32(h ^ stream)`), `pub const fn rand_below(r: u32, n: u32) -> u32` (`((r as u64 * n as u64) >> 32) as u32`), `#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde-free)] pub struct StateHash { pub a: u32, pub b: u32 }` with `pub fn slot(id: u32, fields: &[u32]) -> StateHash` (lane a starts `mix32(id ^ 0x9E3779B9)`, lane b starts `mix32(id ^ 0x85EBCA6B)`, each then folds `h = mix32(h ^ f)` over fields), `pub const fn combine(self, o: StateHash) -> StateHash` (wrapping add per lane), `pub fn to_hex(self) -> String` (`format!("{:08x}{:08x}", a, b)`), `pub fn from_hex(s: &str) -> Option<StateHash>`.

- [ ] **Step 1: Write the failing test** `crates/fixed/tests/hash.rs`:

```rust
use fixed::{mix32, rand, rand_below, StateHash};
#[test] fn vectors() {
    assert_eq!(mix32(0), 0); assert_eq!(mix32(1), 0x688990c0); assert_eq!(mix32(0xdeadbeef), 0xe628c683);
    assert_eq!(rand(1, 2, 3, 4), 0x8f0ba4b8); assert_eq!(rand(0, 0, 0, 0), 0x41f39e5e);
    assert_eq!(rand_below(u32::MAX, 10), 9); assert_eq!(rand_below(0, 10), 0);
}
#[test] fn state_hash_is_order_independent() {
    let s7 = StateHash::slot(7, &[1, 2, 3]); let s8 = StateHash::slot(8, &[4, 5]);
    assert_eq!(s7.to_hex(), "1a788e838b058b68");
    assert_eq!(s7.combine(s8), s8.combine(s7)); assert_eq!(s7.combine(s8).to_hex(), "ec0ea4bd79869131");
    assert_eq!(StateHash::from_hex("ec0ea4bd79869131"), Some(s7.combine(s8)));
}
```

- [ ] **Step 2: Run** `cargo test -p fixed --test hash`. Expected: compile error.
- [ ] **Step 3: Implement** as specified in Interfaces.
- [ ] **Step 4: Run** `cargo test -p fixed`. Expected: PASS.
- [ ] **Step 5: Commit** `[F-04] Add mix32, counter-based rand and StateHash`.

### Task 5: Chunked world positions

**Files:**
- Create: `crates/fixed/src/world.rs`; Modify: `lib.rs`
- Test: `crates/fixed/tests/world.rs`

**Interfaces:**
- Produces: `pub const CHUNK_SHIFT: u32 = 26;` (1024 units), `pub const CHUNK_MASK: i32 = (1 << 26) - 1;`, `pub const MAX_CHUNK_DELTA: i32 = 15;`, `#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub struct WorldPos { pub chunk: [i32; 2], pub local: [Fx; 2] }` with `pub fn rebase(self) -> WorldPos` (per axis: `chunk += local.raw >> 26` (arithmetic, so floor), `local.raw &= CHUNK_MASK`), `pub fn offset(self, d: Vec2Fx) -> WorldPos` (add to local with `ops::add`, then `rebase`), `pub fn delta_to(self, other: WorldPos) -> Vec2Fx` (per axis: `dc = clamp(other.chunk - self.chunk, -15, 15)`; result raw `= ops::add(ops::shl(dc, 26), ops::sub(other.local, self.local))`), `pub fn from_units(x: Fx, y: Fx) -> WorldPos` (chunk 0, local = x, y, then `rebase`).

- [ ] **Step 1: Write the failing test** `crates/fixed/tests/world.rs`:

```rust
use fixed::{Fx, Vec2Fx, WorldPos};
#[test] fn negative_rebases_left_with_positive_local() {
    let p = WorldPos { chunk: [0, 0], local: [Fx(-1), Fx(0)] }.rebase();
    assert_eq!(p.chunk, [-1, 0]); assert_eq!(p.local[0], Fx((1 << 26) - 1));
}
#[test] fn offset_crosses_chunks() {
    let p = WorldPos::from_units(Fx::from_int(1023), Fx::ZERO).offset(Vec2Fx::new(Fx::from_int(2), Fx::ZERO));
    assert_eq!(p.chunk, [1, 0]); assert_eq!(p.local[0], Fx::from_int(1));
}
#[test] fn delta_across_chunks_and_clamped() {
    let a = WorldPos::from_units(Fx::from_int(1020), Fx::ZERO); let b = WorldPos::from_units(Fx::from_int(1030), Fx::ZERO);
    assert_eq!(a.delta_to(b).x, Fx::from_int(10));
    let far = WorldPos { chunk: [100, 0], local: [Fx::ZERO; 2] };
    assert_eq!(WorldPos::default().delta_to(far).x, Fx::from_int(15 * 1024));
}
```

- [ ] **Step 2: Run** `cargo test -p fixed --test world`. Expected: compile error.
- [ ] **Step 3: Implement** as specified.
- [ ] **Step 4: Run** `cargo test -p fixed`. Expected: PASS.
- [ ] **Step 5: Commit** `[F-05] Add chunked world positions with floor rebasing`.

### Task 6: Gate core: worktrees, lock, report, clean-tree and size checks

**Files:**
- Create: `xtask/Cargo.toml` (deps `clap`, `anyhow`, `serde`, `serde_json`), `xtask/src/main.rs`, `xtask/src/gate/mod.rs`, `xtask/src/gate/report.rs`, `xtask/src/gate/git.rs`, `xtask/src/gate/checks/size.rs`, `xtask/src/gate/checks/clean.rs`, `xtask/registry.json`
- Test: `xtask/tests/gate_size.rs`, `xtask/tests/support/mod.rs` (makes a throwaway git repo in a temp dir with given commits)

**Interfaces:**
- Produces: `cargo xtask gate [--parent REF] [--candidate REF] [--full] [--no-test-reason TEXT] [--allow-protected-edits] [--rebaseline]`. Library-style functions in `xtask` (expose them through `xtask/src/lib.rs` so tests can call them): `pub fn changed_source_lines(repo: &Path, parent: &str, candidate: &str) -> anyhow::Result<u32>` (counts added plus removed lines from `git diff --numstat` limited to `crates/*/src/**`, `xtask/src/**`, `**/*.wgsl`), `pub struct Report { rows: Vec<(String, Status, String)> }` with `pub fn add(&mut self, check: &str, status: Status, detail: &str)`, `pub fn failed(&self) -> bool`, `pub fn write(&self, path: &Path, tier: Tier) -> anyhow::Result<()>`; `pub enum Status { Pass, Fail, Skip }`, `pub enum Tier { Step, Full }`. `registry.json` shape: `{"checks": [{"id": "clean", "active": true}, ...]}` listing ids `clean, size, protected, static, red_green, tests, twins, determinism, golden, fuzz, scorecard`; inactive checks print `SKIP (inactive)`.
- The report goes to `target/gate/report-<candidate sha 12>.md`; its last line is `GATE: PASS (step tier)`, `GATE: PASS (full tier)` or `GATE: FAIL`. The gate holds an exclusive lock on `~/.engine-gate.lock` for its whole run. Parent and candidate are checked out as detached worktrees under `target/gate/wt-<sha12>` with their own `CARGO_TARGET_DIR`, created once and reused.

- [ ] **Step 1: Write the failing test** `xtask/tests/gate_size.rs`: build a temp repo where the candidate adds 301 lines to `crates/a/src/lib.rs` and 50 lines to `crates/a/tests/t.rs`; assert `changed_source_lines(..) == 301`; a second case with 300 source lines asserts `300`. A third test calls `Report::add` with one `Fail` and asserts `failed()` and that the written file ends with `GATE: FAIL`.
- [ ] **Step 2: Run** `cargo test -p xtask --test gate_size`. Expected: compile error.
- [ ] **Step 3: Implement** the gate entry point, `git.rs` (thin wrappers over `git` via `std::process::Command`), the lock (`std::fs::File::try_lock` from std, blocking `lock`), worktree creation, the clean check (candidate resolves to a commit and, when it is `HEAD`, `git status --porcelain` is empty), and the size check (`FAIL` above 300 with "split the step").
- [ ] **Step 4: Run** `cargo test -p xtask` and `cargo xtask gate --candidate HEAD`. Expected: tests pass; the gate prints `[PASS] clean`, `[PASS] size`, `SKIP (inactive)` for the rest, writes the report.
- [ ] **Step 5: Commit** `[F-06] Add the gate core with clean and size checks`.

### Task 7: Gate check: protected files and assertions

**Files:**
- Create: `xtask/src/gate/checks/protected.rs`, `xtask/src/gate/assertions.rs`
- Test: `xtask/tests/gate_protected.rs`

**Interfaces:**
- Produces: `pub fn assertion_lines(text: &str) -> BTreeSet<usize>` (1-based lines inside `assert!`, `assert_eq!`, `assert_ne!`, `debug_assert*!`, `prop_assert*!` or `panic!` calls, from the macro name to its closing bracket, skipping brackets inside strings, raw strings, byte strings, char literals and comments; an unclosed call protects the rest of the file). Port the algorithm of `assertion_lines` in `$HOME/code/macOS apps/Hamper/tools/parity/gate.py`. `pub fn protected_violations(repo: &Path, parent: &str, candidate: &str) -> anyhow::Result<Vec<String>>` returns one message per violation: a removed or edited assertion line in `crates/*/tests/**` or `xtask/tests/**`; any change under `scenarios/`, `golden/`, `scorecard/baseline.json`; any change under `xtask/` once `docs/BASELINE.md` exists and contains a line `xtask frozen at <sha>`. `--allow-protected-edits` turns violations into a `PASS` with the list in the report.

- [ ] **Step 1: Write the failing test** `xtask/tests/gate_protected.rs` with cases: (a) `assertion_lines` on a multi-line `assert_eq!(a,\n "x)" ,\n b);` returns lines 1 to 3; (b) a `// assert!(x)` comment line is not included; (c) a temp-repo commit that changes `assert_eq!(f(), 3)` to `assert_eq!(f(), 4)` gives one violation naming the file and line; (d) adding a new assertion gives none; (e) touching `scenarios/x.json` gives one violation.
- [ ] **Step 2: Run** `cargo test -p xtask --test gate_protected`. Expected: compile error.
- [ ] **Step 3: Implement** and register as check `protected`, active.
- [ ] **Step 4: Run** `cargo test -p xtask`. Expected: PASS.
- [ ] **Step 5: Commit** `[F-07] Add the protected-files gate check`.

### Task 8: Gate check: static checks

**Files:**
- Create: `xtask/src/gate/checks/static_checks.rs`, `deny.toml`
- Test: `xtask/tests/gate_static.rs`

**Interfaces:**
- Produces: `pub fn float_violations(src: &str) -> Vec<usize>` (lines with the tokens `f32` or `f64`, or a float literal matching `\b[0-9][0-9_]*\.[0-9]` or `[0-9]e[0-9]`, outside comments and string literals), `pub fn missing_forbid_unsafe(repo: &Path) -> Vec<PathBuf>` (crate roots `crates/*/src/lib.rs`, `crates/*/src/main.rs`, `xtask/src/{lib,main}.rs` lacking `#![forbid(unsafe_code)]`). The `static` check runs, in the candidate worktree: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `float_violations` over `crates/fixed/src/**` and `crates/sim/src/**`; `missing_forbid_unsafe`; `cargo deny check` with `deny.toml` allowing only the approved dependency list (and their transitive dependencies) and permissive licenses (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0). If `cargo-deny` is not installed the check fails with the install command (`cargo install cargo-deny --locked`), it is never skipped. The scenario-name lint is added in Task 19.

- [ ] **Step 1: Write the failing test** `xtask/tests/gate_static.rs`: `float_violations("let a = 1.5;\n// 2.0\nlet s = \"3.0\";\nlet b: f32 = x;\nlet c = 10;")` returns `[1, 4]`; a temp repo with a crate root missing the attribute is reported.
- [ ] **Step 2: Run** `cargo test -p xtask --test gate_static`. Expected: compile error.
- [ ] **Step 3: Implement** and register `static`, active. Install `cargo-deny` locally if missing.
- [ ] **Step 4: Run** `cargo test -p xtask` and `cargo xtask gate --candidate HEAD`. Expected: `[PASS] static`.
- [ ] **Step 5: Commit** `[F-08] Add the static gate checks`.

### Task 9: Gate checks: red then green, and the test suite

**Files:**
- Create: `xtask/src/gate/checks/red_green.rs`, `xtask/src/gate/checks/tests.rs`
- Test: `xtask/tests/gate_red_green.rs`

**Interfaces:**
- Produces: `pub enum RedResult { Assertion, MissingSymbols, OtherCompileError(Vec<String>), Passed }` and `pub fn classify_parent_run(cargo_output: &str, exit_ok: bool) -> RedResult`: `Assertion` when a test panicked (`panicked at`); `MissingSymbols` when compilation failed and every `error[E....]` code is in `{E0425, E0433, E0412, E0432, E0599, E0560, E0609}`; `OtherCompileError(codes)` otherwise; `Passed` when it ran green. The `red_green` check: for each test file added or changed under `crates/*/tests/` or `xtask/tests/` (excluding `tests/support/**`), copy the candidate's version into the parent worktree, run `cargo test -p <crate> --test <stem>`, require `Assertion` or `MissingSymbols`, then require it passes on the candidate. No such file and no `--no-test-reason` gives `FAIL`. The `tests` check runs `cargo test --workspace` and `cargo test --workspace --release`, both must pass, and reports the passed counts.

- [ ] **Step 1: Write the failing test** `xtask/tests/gate_red_green.rs`: `classify_parent_run` on captured output strings: one with `thread 'x' panicked at` gives `Assertion`; one with `error[E0425]` and `error[E0433]` only gives `MissingSymbols`; one with `error[E0308]` gives `OtherCompileError(vec!["E0308"])`; success gives `Passed`.
- [ ] **Step 2: Run** `cargo test -p xtask --test gate_red_green`. Expected: compile error.
- [ ] **Step 3: Implement** both checks and register them active.
- [ ] **Step 4: Run** `cargo test -p xtask`, then `cargo xtask gate` on this commit. Expected: `GATE: PASS (step tier)`. Paste the report into the LOG entry. From the next task on, every task ends with this gate.
- [ ] **Step 5: Commit** `[F-09] Add the red-then-green and test-suite gate checks`.

> From Task 10 on, each task's final steps are: run `cargo xtask gate`, paste the report unedited into the task's `docs/LOG.md` entry, commit the LOG, fast-forward `horde-foundation` only on `GATE: PASS (step tier)`, and hand the step to a reviewer who reruns the gate. These steps are written once here and not repeated below.

### Task 10: `sim` crate: scenario format, validation and schema

**Files:**
- Create: `crates/sim/Cargo.toml` (deps `fixed`, `serde`, `serde_json`, `schemars`, `rayon`, `thiserror`), `crates/sim/src/lib.rs`, `crates/sim/src/scenario.rs`
- Test: `crates/sim/tests/scenario.rs`, `crates/sim/tests/data/minimal.json`

**Interfaces:**
- Produces (all `#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]`, `#[serde(deny_unknown_fields)]`; every decimal field is a JSON string parsed with `Fx::parse`):
  - `Scenario { name: String, seed: u32, tick_rate: u32 /* default 60 */, ticks: u32, arena: Arena, capacity: u32, spawn: Spawn, enemy: EnemyParams, player: PlayerParams, script: Vec<ScriptSegment> }`
  - `Arena { origin_chunk: [i32; 2], size_chunks: [u32; 2] }`; `Spawn` is `#[serde(tag = "kind", rename_all = "snake_case")]` with `Uniform` and `NearPlayer { radius: String }`
  - `EnemyParams { radius, max_speed, accel, separation: String; max_neighbors: u32; health: i32; respawn_delay: u32 }`
  - `PlayerParams { start: [String; 2] /* arena-relative units */, radius, speed, aura_radius: String; aura_damage: i32; contact_damage: i32 }`
  - `ScriptSegment { ticks: u32, r#move: [i8; 2] }`
- `pub fn load_scenario(json: &str) -> Result<Scenario, ScenarioError>` and `pub struct ScenarioError { pub path: String, pub message: String }` (`Display`: `"{path}: {message}"`). Parse errors map serde's error to `path` = `"$"` plus its line and column in `message`. Then `pub fn validate(&self) -> Result<Resolved, ScenarioError>` checks: `tick_rate` 1 to 240; `ticks` at least 1; `capacity` 1 to 16,777,216; `size_chunks` each 1 to 64; `max_neighbors` 1 to 64; `max_speed` above 0 and at most 64; every radius above 0 and at most 64; every decimal parses (path names the field, for example `"enemy.max_speed"`); script non-empty, each `ticks` at least 1, each move component in -1..=1; player start inside the arena. `Resolved` holds the same data with `Fx` values (fields named as in the scenario).
- `pub fn scenario_schema() -> serde_json::Value`.

- [ ] **Step 1: Write the failing test** `crates/sim/tests/scenario.rs`: `minimal.json` (capacity 8, 1x1 chunk, one script segment) loads and validates; `enemy.max_speed: "99999.5"` gives `path == "enemy.max_speed"`; `"1e3"` gives the same path; an unknown field gives `path == "$"`; `max_neighbors: 0` gives `path == "enemy.max_neighbors"`; `capacity: 0` gives `path == "capacity"`; `scenario_schema()["properties"]` contains `"enemy"`.
- [ ] **Step 2: Run** `cargo test -p sim --test scenario`. Expected: compile error.
- [ ] **Step 3: Implement.** `Scenario::input_at(&self, tick: u32) -> [i8; 2]` (the script repeats: tick modulo total script ticks) also lives here.
- [ ] **Step 4: Run** `cargo test -p sim`, then the gate.
- [ ] **Step 5: Commit** `[F-10] Add the scenario format with validation and schema`.

### Task 11: World state, spawning and the player

**Files:**
- Create: `crates/sim/src/world.rs`, `crates/sim/src/spawn.rs`, `crates/sim/src/player.rs`
- Test: `crates/sim/tests/world.rs`

**Interfaces:**
- Produces: `pub const STATE_ALIVE: u32 = 1;` `pub struct Horde { pub chunk_x: Vec<i32>, pub chunk_y: Vec<i32>, pub local_x: Vec<i32>, pub local_y: Vec<i32>, pub vel_x: Vec<i32>, pub vel_y: Vec<i32>, pub health: Vec<i32>, pub state: Vec<u32>, pub respawn_at: Vec<u32> }` (structure of arrays, raw integers, length `capacity`) with `pub fn pos(&self, i: usize) -> WorldPos`, `pub fn set_pos(&mut self, i: usize, p: WorldPos)`, `pub fn alive(&self, i: usize) -> bool`. `pub struct Player { pub pos: WorldPos, pub damage_taken: u32 }`. `#[derive(Clone)] pub struct World { pub tick: u32, pub player: Player, pub horde: Horde, pub params: Resolved }`. `pub fn spawn_world(r: &Resolved) -> World` (tick 0). `pub fn spawn_position(r: &Resolved, player: WorldPos, tick: u32, id: u32) -> WorldPos`: `Uniform` uses `rand(seed, tick, id, 0)` and stream 1 with `rand_below` over the arena's raw extent per axis; `NearPlayer` places at player position plus a uniform offset in the square of side `2 * radius`, clamped to the arena. `pub fn move_player(w: &mut World, input: [i8; 2])`: displacement `speed` per axis, multiplied by `Fx(46341)` on both axes when both are non-zero, then clamped inside the arena.
- `World::hash(&self) -> StateHash`: `StateHash::slot(u32::MAX, &[player chunk x, chunk y, local x, local y, damage_taken] as u32)` combined with `StateHash::slot(i, &[chunk_x, chunk_y, local_x, local_y, vel_x, vel_y, health, state, respawn_at] as u32)` for every slot.

- [ ] **Step 1: Write the failing test** `crates/sim/tests/world.rs`: spawning `minimal.json` twice gives equal hashes; changing the seed changes the hash; every spawned enemy is inside the arena and alive with `health == enemy.health`; `move_player` with `[1, 1]` from start moves by `speed * 46341 >> 16` per axis; moving into the arena edge clamps.
- [ ] **Step 2: Run** `cargo test -p sim --test world`. Expected: compile error.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p sim`, then the gate.
- [ ] **Step 5: Commit** `[F-11] Add world state, spawning and player movement`.

### Task 12: The `Simulator` trait and the single-threaded tick skeleton

**Files:**
- Create: `crates/sim/src/simulator.rs`, `crates/sim/src/cpu.rs`
- Test: `crates/sim/tests/simulator.rs`

**Interfaces:**
- Produces: `pub trait Simulator { fn tick(&mut self, input: [i8; 2]) -> StateHash; fn tick_index(&self) -> u32; fn state_hash(&self) -> StateHash; fn snapshot(&self) -> Snapshot; fn restore(&mut self, s: &Snapshot); }`, `#[derive(Clone)] pub struct Snapshot { pub world: World }`, `pub enum Threads { Single, Multi }`, `pub struct CpuSim { world: World, threads: Threads }` with `pub fn new(r: &Resolved, threads: Threads) -> CpuSim`. `pub fn run(sim: &mut dyn Simulator, scenario: &Scenario, ticks: u32) -> Vec<StateHash>` (feeds `scenario.input_at(tick)`). In this task `tick` only does: `move_player`, then `tick += 1`, then returns `world.hash()`. Later tasks insert the horde steps in this order: bin, sort, ranges (Task 13), steer and integrate (Task 14), interact (Task 15).

- [ ] **Step 1: Write the failing test**: `run` on `minimal.json` for 100 ticks twice gives identical vectors of length 100; `snapshot` at tick 40, run to 100, `restore`, run 60 again gives the same last hash.
- [ ] **Step 2: Run** `cargo test -p sim --test simulator`. Expected: compile error.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p sim`, then the gate.
- [ ] **Step 5: Commit** `[F-12] Add the Simulator trait and the CPU tick skeleton`.

### Task 13: Binning, sorting and cell ranges

**Files:**
- Create: `crates/sim/src/grid.rs`; Modify: `crates/sim/src/cpu.rs`
- Test: `crates/sim/tests/grid.rs`

**Interfaces:**
- Produces: `pub const CELL_SHIFT: u32 = 17;` (2 units per cell), `pub struct Grid { pub width: u32, pub height: u32, pub keys: Vec<u64>, pub cell_start: Vec<u32>, pub cell_end: Vec<u32> }` (`width = size_chunks[0] << (26 - 17)`, same for height), `pub fn cell_of(r: &Resolved, p: WorldPos) -> u32` (arena-relative cell x and y, clamped to the grid, `y * width + x`), `pub fn build_grid(w: &World, grid: &mut Grid)`: key per slot is `((cell as u64) << 32) | id` for alive slots and `(u32::MAX as u64) << 32 | id` for dead slots; keys sorted ascending (keys are unique, so any correct sort gives the same order); `cell_start[c]` and `cell_end[c]` give the half-open range of sorted positions in cell `c` (empty cells have `start == end`). `Grid` is reused across ticks (no reallocation once sized). Called at the start of the horde phase on the state before integration.

- [ ] **Step 1: Write the failing test**: 4 entities placed by hand (two in cell 0, one in cell 5, one dead) give `keys` ordered as cell 0 ids ascending, then cell 5, then the dead one; `cell_end[0] - cell_start[0] == 2`; every cell other than 0 and 5 is empty; a 1x1-chunk arena gives `width == 512`.
- [ ] **Step 2: Run** `cargo test -p sim --test grid`. Expected: compile error.
- [ ] **Step 3: Implement** with `sort_unstable` (single-threaded path) and integrate into `CpuSim::tick`.
- [ ] **Step 4: Run** `cargo test -p sim`, then the gate.
- [ ] **Step 5: Commit** `[F-13] Add deterministic binning, sorting and cell ranges`.

### Task 14: Steering and integration

**Files:**
- Create: `crates/sim/src/steer.rs`; Modify: `crates/sim/src/cpu.rs`
- Test: `crates/sim/tests/steer.rs`

**Interfaces:**
- Produces: `pub fn steer_one(w: &World, grid: &Grid, i: usize) -> (WorldPos, Vec2Fx)` returning the new position and velocity of alive slot `i`, reading only the previous state, and `pub fn neighbors_considered(w: &World, grid: &Grid, i: usize) -> u32` (for tests). The tick writes results into a second `Horde` buffer and swaps (double buffering). The algorithm (pinned, because the GPU twin will copy it exactly):

```text
me = pos(i); v = vel(i); r2 = (2 * enemy.radius) as raw; cap = enemy.max_neighbors
seek = me.delta_to(player.pos).normalize_or_zero().scale(enemy.max_speed)
push = ZERO; n = 0
for dy in -1..=1, dx in -1..=1 (in that order), for sorted index k in that cell's range (ascending):
    j = id of keys[k]; if j == i continue; if n == cap break out of all loops
    n += 1; d = pos(j).delta_to(me)
    if d.length_sq_raw() < (r2 as u64)^2 : push = push.add(d)   (wrapping)
desired = seek.add(push.scale(enemy.separation))
v = v.add(desired.sub(v).scale(enemy.accel))
if v.length_raw() > max_speed.raw: v = v.normalize_or_zero().scale(enemy.max_speed)
p = me.offset(v), then clamp p inside the arena (per axis, to [arena min, arena max - 1 raw])
```

Neighbors are taken from the 3x3 cells around `cell_of(me)`, skipping cells outside the grid.

- [ ] **Step 1: Write the failing test**: one enemy and the player 10 units to the right: after one tick its x velocity is positive and its y velocity zero; after 1000 ticks its speed never exceeded `max_speed`; a clump scenario of 200 enemies at the same point with `max_neighbors = 16` gives `neighbors_considered <= 16` for every enemy and two runs give equal hashes; an enemy at the arena edge moving outward stays inside.
- [ ] **Step 2: Run** `cargo test -p sim --test steer`. Expected: compile error.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p sim`, then the gate.
- [ ] **Step 5: Commit** `[F-14] Add steering and integration with a neighbor cap`.

### Task 15: Contact damage, the aura, death and respawn

**Files:**
- Create: `crates/sim/src/interact.rs`; Modify: `crates/sim/src/cpu.rs`
- Test: `crates/sim/tests/interact.rs`

**Interfaces:**
- Produces: `pub fn interact_one(w: &World, next: &mut Horde, i: usize) -> u32` (returns the contact damage this slot deals to the player this tick, 0 or `contact_damage`), run on the post-integration positions in `next`. Rules, per slot `i`:
  - Alive and `dist_sq(enemy, player) < (enemy.radius + player.radius)^2`: returns `contact_damage`.
  - Alive and `dist_sq < aura_radius^2`: `health = ops::sub(health, aura_damage)`; if `health <= 0`: clear `STATE_ALIVE`, `respawn_at = tick + respawn_delay`, velocity zero.
  - Dead and `tick >= respawn_at`: position `spawn_position(r, player.pos, tick, i)`, health full, velocity zero, set `STATE_ALIVE`.
  - Player `damage_taken = damage_taken.wrapping_add(sum of returns)` (wrapping, order-independent).

- [ ] **Step 1: Write the failing test**: an enemy placed inside the aura with `health = 3` and `aura_damage = 1` dies on the third tick and respawns exactly `respawn_delay` ticks later with full health; an enemy touching the player adds `contact_damage` per tick to `damage_taken`; a scenario with `capacity = 1` runs 500 ticks; a scenario where every enemy starts inside the aura with `health = 1` runs 500 ticks with all slots dead at tick 2 and hashes equal across two runs.
- [ ] **Step 2: Run** `cargo test -p sim --test interact`. Expected: compile error.
- [ ] **Step 3: Implement** and add to the tick after steer and integrate.
- [ ] **Step 4: Run** `cargo test -p sim`, then the gate.
- [ ] **Step 5: Commit** `[F-15] Add contact damage, the aura, death and respawn`.

### Task 16: The multithreaded CPU path

**Files:**
- Modify: `crates/sim/src/cpu.rs`, `crates/sim/src/grid.rs`
- Test: `crates/sim/tests/threads.rs`

**Interfaces:**
- Produces: `Threads::Multi` uses `rayon`: parallel key building, `par_sort_unstable` on keys, cell ranges, then `par_iter` over slots for steer and integrate and for interact (each writes only its own slot in `next`), and a parallel wrapping sum for player damage and for `World::hash`. `pub fn with_thread_count(n: usize, f: impl FnOnce() + Send)` runs `f` inside a dedicated `rayon::ThreadPool` of `n` threads (for tests and the gate).

- [ ] **Step 1: Write the failing test**: for a 20,000-enemy test scenario over 200 ticks, `Threads::Single` and `Threads::Multi` under thread counts 1, 3, 14 and 64 give identical hash vectors; a capacity-1 scenario under 64 threads matches single.
- [ ] **Step 2: Run** `cargo test -p sim --test threads --release`. Expected: compile error.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p sim --release`, then the gate.
- [ ] **Step 5: Commit** `[F-16] Add the multithreaded CPU simulation path`.

### Task 17: Snapshots and seek

**Files:**
- Create: `crates/sim/src/seek.rs`
- Test: `crates/sim/tests/seek.rs`

**Interfaces:**
- Produces: `pub struct Timeline { every: u32, snaps: Vec<Snapshot> }` with `pub fn new(every: u32) -> Timeline`, `pub fn record(&mut self, sim: &dyn Simulator)` (keeps a snapshot when `tick_index() % every == 0`), `pub fn seek(&self, sim: &mut dyn Simulator, scenario: &Scenario, inputs: Option<&[[i8; 2]]>, tick: u32) -> StateHash` (restore the latest snapshot at or before `tick`, simulate forward with recorded `inputs` if given, else the scenario script).

- [ ] **Step 1: Write the failing test**: run 300 ticks recording every 50; `seek` to 0, 1, 137, 250 and 300 each gives the same hash as the straight run at that tick; seeking backwards after seeking forwards works.
- [ ] **Step 2: Run** `cargo test -p sim --test seek`. Expected: compile error.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p sim`, then the gate.
- [ ] **Step 5: Commit** `[F-17] Add snapshots and seek`.

### Task 18: The `replay` crate

**Files:**
- Create: `crates/replay/Cargo.toml` (deps `fixed`, `sim`, `serde`, `serde_json`, `thiserror`), `crates/replay/src/lib.rs`
- Test: `crates/replay/tests/replay.rs`

**Interfaces:**
- Produces: `#[derive(Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)] pub struct Replay { pub version: u32 /* 1 */, pub scenario: Scenario, pub inputs: Vec<[i8; 2]>, pub hashes: Vec<String> }`, `pub fn record(scenario: &Scenario, sim: &mut dyn Simulator, ticks: u32) -> Replay`, `pub fn load_replay(json: &str) -> Result<Replay, ScenarioError>` (validates the embedded scenario, `inputs.len() == hashes.len()`, every hash parses), `pub fn verify(replay: &Replay, sim: &mut dyn Simulator) -> Option<Divergence>` with `pub struct Divergence { pub tick: u32, pub expected: String, pub actual: String }`, and `pub fn first_divergence(a: &[StateHash], b: &[StateHash]) -> Option<u32>` (first differing index, or the shorter length when one is a prefix of the other).

- [ ] **Step 1: Write the failing test**: record 200 ticks, serialize and load, `verify` with a fresh `CpuSim` (single and multi) gives `None`; flipping one input at tick 120 makes `verify` report `tick == 120`; `first_divergence` on equal, prefix and differing vectors gives `None`, the prefix length and the index.
- [ ] **Step 2: Run** `cargo test -p replay`. Expected: compile error.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace`, then the gate.
- [ ] **Step 5: Commit** `[F-18] Add replay recording and verification`.

### Task 19: Tuning scenarios, the determinism gate check and the scenario-name lint

**Files:**
- Create: `scenarios/swarm-100k.json`, `scenarios/swarm-1m.json`, `scenarios/swarm-10m.json`, `scenarios/clump-1m.json`, `xtask/src/gate/checks/determinism.rs`; Modify: `xtask/src/gate/checks/static_checks.rs`, `xtask/Cargo.toml` (deps `sim`, `replay`, `rayon`)
- Test: `xtask/tests/gate_determinism.rs`

**Interfaces:**
- Scenario values (shared by all four unless stated): `tick_rate` 60, `ticks` 3600, `enemy`: radius `"0.5"`, max_speed `"0.2"`, accel `"0.1"`, separation `"0.5"`, max_neighbors 16, health 30, respawn_delay 120; `player`: start at the arena centre, radius `"1"`, speed `"0.25"`, aura_radius `"6"`, aura_damage 1, contact_damage 1; script: `[1,0]` 240 ticks, `[0,1]` 240, `[-1,0]` 240, `[0,-1]` 240.
  - `swarm-100k`: seed 2873106941, capacity 100,000, arena 1x1 chunks at `[0,0]`, spawn `uniform`.
  - `swarm-1m`: seed 3390212577, capacity 1,000,000, arena 2x2 at `[-1,-1]` (so negative chunks are exercised), `uniform`.
  - `swarm-10m`: seed 1747380089, capacity 10,000,000, arena 6x6 at `[-3,-3]`, `uniform`.
  - `clump-1m`: seed 4011978323, capacity 1,000,000, arena 2x2 at `[0,0]`, `near_player` radius `"64"`.
- Produces: the `determinism` check. Scenarios come from `scenarios/` and from the held-out directory `$ENGINE_CORPUS/held-out` (default `~/engine-corpus/held-out`; missing directory is `FAIL` once `docs/BASELINE.md` exists, a note before). Step tier: scenarios with capacity at most 1,000,000, `min(ticks, 300)` ticks. Full tier: every scenario, full `ticks`. Per scenario: `Single` run twice, `Multi` run twice (default pool and a 3-thread pool), recorded replay verified, and `Timeline` seek to three ticks (`ticks/3`, `ticks/2`, `ticks-1`); all hash vectors must be identical. On mismatch the report names the scenario, the implementation and `first_divergence`. The static check gains the scenario-name lint: every scenario `name` and every `seed` (decimal and lowercase hex) from both directories must not appear in `crates/*/src/**` or `xtask/src/**`.

- [ ] **Step 1: Write the failing test** `xtask/tests/gate_determinism.rs`: `determinism_for(scenario_json, Tier::Step)` on a small inline scenario returns `Ok(())`; on a scenario wrapped in a deliberately nondeterministic test simulator (a test-only `Simulator` that perturbs the hash on a second instance) returns an error naming tick and implementation; the lint flags a source file containing `"swarm-1m"` and one containing `3390212577`.
- [ ] **Step 2: Run** `cargo test -p xtask --test gate_determinism`. Expected: compile error.
- [ ] **Step 3: Implement**, add the scenario files, activate `determinism` in `registry.json`.
- [ ] **Step 4: Run** `cargo xtask gate`. Expected: `[PASS] determinism` with per-scenario times in the report, total step-tier wall clock recorded in the LOG (target about 15 minutes for the whole gate; if over, record the breakdown and propose tick counts in the LOG rather than changing the tier rules).
- [ ] **Step 5: Commit** `[F-19] Add tuning scenarios and the determinism gate check`.

### Task 20: Fuzzing

**Files:**
- Create: `fuzz/Cargo.toml` (excluded from the workspace, `cargo-fuzz` layout), `fuzz/rust-toolchain.toml` (a pinned nightly, for example `nightly-2026-11-20`; record the exact one in the LOG), `fuzz/fuzz_targets/scenario_json.rs`, `fuzz/fuzz_targets/replay_json.rs`, `fuzz/seeds/<target>/` (copies of the tuning scenarios and a small recorded replay), `xtask/src/gate/checks/fuzz.rs`
- Test: `xtask/tests/gate_fuzz.rs`

**Interfaces:**
- Targets call `sim::load_scenario` then `validate`, and `replay::load_replay`; neither may panic on any input. The `fuzz` check runs each target with `-runs=200000` (step tier) or `-runs=2000000` (full), `-seed=<cksum of target name modulo 1000003>`, `-max_len=65536`, `-timeout=10`, `-rss_limit_mb=2048`, a fresh temporary corpus seeded from `fuzz/seeds/<target>`, like Hamper's `fuzz/ci.sh`. Any crash, hang or memory limit is `FAIL` and the artifact is copied to `fuzz/artifacts/<target>/`; the fix for it must add the input as a regression test in `crates/sim/tests/regressions.rs` or `crates/replay/tests/regressions.rs`. Missing nightly or `cargo-fuzz` is `FAIL` with the install commands.
- Produces: `pub fn fuzz_seed(target: &str) -> u32` (POSIX `cksum` CRC of the name, modulo 1000003).

- [ ] **Step 1: Write the failing test**: `fuzz_seed("scenario_json")` equals the value printed by `printf scenario_json | cksum | awk '{print $1 % 1000003}'` (compute it once and pin it in the test).
- [ ] **Step 2: Run** `cargo test -p xtask --test gate_fuzz`. Expected: compile error.
- [ ] **Step 3: Implement**, install the pinned nightly and `cargo-fuzz`, activate `fuzz`.
- [ ] **Step 4: Run** `cargo xtask gate`. Expected: `[PASS] fuzz`. Fix any finding first, each with its regression test.
- [ ] **Step 5: Commit** `[F-20] Add fixed-seed fuzzing of the scenario and replay parsers`.

### Task 21: The CPU scorecard, reported but not enforced

**Files:**
- Create: `xtask/src/gate/checks/scorecard.rs`, `xtask/src/bench.rs`
- Test: `xtask/tests/gate_scorecard.rs`

**Interfaces:**
- Produces: `cargo xtask bench --scenario <path> [--ticks N] [--threads single|multi] --json`, printing `{"scenario": ..., "threads": ..., "ticks": N, "tick_ns": {"median": u64, "p99": u64, "max": u64}, "peak_rss_bytes": u64}` after a warm-up of `min(60, ticks/10)` ticks. Peak RSS comes from `getrusage(RUSAGE_SELF).ru_maxrss` through `std::process::Command` running `/usr/bin/time -l` on a child `cargo xtask bench` process (no `libc` dependency). The `scorecard` check, step tier: each tuning and held-out scenario of at most 1M capacity, `Multi`, 300 ticks; full tier: all scenarios, both paths. Parent and candidate are run interleaved, 5 times each, medians compared. Until `scorecard/baseline.json` exists the check is `PASS` with the comparison table in the report and any metric more than 5% worse marked `WOULD FAIL`; after it exists, 5% per step against the parent and 10% against the baseline are enforced (spec 6.1c), with the machine-load rerun rule of spec Section 6.2 check 11.
- Produces: `pub fn percentile(sorted: &[u64], p: u32) -> u64` (nearest rank).

- [ ] **Step 1: Write the failing test**: `percentile(&[1,2,3,4,5,6,7,8,9,10], 50) == 5`, `percentile(.., 99) == 10`, `percentile(&[7], 99) == 7`; `compare(parent, candidate)` on two synthetic reports marks a 6% slower median `WOULD FAIL` before a baseline exists and `FAIL` after.
- [ ] **Step 2: Run** `cargo test -p xtask --test gate_scorecard`. Expected: compile error.
- [ ] **Step 3: Implement**, activate `scorecard`.
- [ ] **Step 4: Run** `cargo xtask gate`. Expected: `[PASS] scorecard` with the table.
- [ ] **Step 5: Commit** `[F-21] Add the CPU scorecard, reported but not enforced`.

### Task 22: Close Phase 0: held-out scenarios, the freeze, the full tier and the pull request

**Files:**
- Create: `docs/BASELINE.md`
- Outside the repo: `~/engine-corpus/held-out/churn-2m.json`, `~/engine-corpus/held-out/sparse-4m.json`

- [ ] **Step 1: Held-out scenarios, by a separate agent.** The controller dispatches a fresh agent that has not worked on any task, with only this brief: write two scenario files in the format of `crates/sim/src/scenario.rs` (schema: `cargo run -p xtask -- schema scenario` is not available yet, so give it `scenario_schema()` output) to `~/engine-corpus/held-out/`: `churn-2m` (capacity 2,000,000, respawn_delay at most 10, aura large enough that a large share of the horde dies every second) and `sparse-4m` (capacity 4,000,000, an arena of at least 16x16 chunks with a non-zero origin). It chooses its own seeds and other values, validates both with `sim::load_scenario`, and reports only that they validate. Implementation agents never open that directory.
- [ ] **Step 2: Run** `cargo xtask gate --full` on the tip of `horde-foundation`. Expected: `GATE: PASS (full tier)`, including the held-out scenarios. Paste the report into the LOG.
- [ ] **Step 3: Write `docs/BASELINE.md`** with the lines `xtask frozen at <sha of the tip>`, the pinned nightly, the registry contents and each check's activation commit. From now on `xtask/` changes are `[scorer]` commits needing reviewer acceptance.
- [ ] **Step 4: Commit** `[F-22] Freeze the gate and record Phase 0`, then open a pull request from `horde-foundation` into `develop` titled "Foundation plan 1: deterministic CPU simulation and the merge gate", body summarizing tasks F-01 to F-22, the full-tier report, and ending with the attribution line in effect.
