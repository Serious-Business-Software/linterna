# Log

One entry per step. Each entry has: the plan (what the step does), the hypothesis if it is a performance change ("X costs this much because Y; changing it should move metric M by about Z"), the name of the test that fails first, then the results. Gate reports are pasted unedited.

## [F-01] Workspace skeleton and WGSL-exact integer operations

Plan: create the Cargo workspace, toolchain pin (1.95.0), and the `fixed` crate with `fixed::ops` (wrapping add, sub, mul; truncating div and rem with WGSL zero and overflow rules; masked shifts).

Hypothesis: none (not a performance change).

First failing test: `crates/fixed/tests/ops.rs` (`wrapping`, `division_matches_wgsl`, `shifts_mask_amount`); failed with E0432 (unresolved import `fixed::ops`) before implementation.

Notes: the workspace members list is `crates/*` only because Cargo rejects the missing `xtask` member; Task 6 adds `xtask` to the list. No gate exists yet (Phase 0).

Results: `cargo test --workspace` passes (3 tests), `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean.
