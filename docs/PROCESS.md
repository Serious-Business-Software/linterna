# Working process

These are the working rules, copied from spec Sections 6.1 to 6.1d.

## 6.1 How work is done

1. Work happens in **steps**. Each step is one hypothesis or one capability, changed in one place: at most 300 changed lines in non-test Rust and WGSL source (the gate enforces this), one branch `step/<task-id>-s<N>-<short-name>` from the current tip of the integration branch `horde-foundation` (made once from `develop`).
2. Before writing code, the step's plan goes in its LOG entry (`docs/LOG.md`): what it does, the hypothesis if it is a performance change ("X costs this much because Y; changing it should move metric M by about Z"), and the name of the test that will fail first.
3. The failing test is written first and seen to fail. Then the smallest change that makes it pass.
4. The gate runs on the step's commit. The step is fast-forwarded into `horde-foundation` only on `GATE: PASS`. The next step starts from the new tip; never stack a step on an unmerged one.
5. If the gate fails twice for a reason not predicted, stop: park the branch, write in the LOG what failed and what was learned, move on.
6. At milestone boundaries, `horde-foundation` goes into `develop` by pull request.
7. Commit messages start with the task id in brackets (`[F-03] Add the Q16.16 integer square root`) and end with the attribution lines in effect.
8. The gate report is pasted unedited into the LOG entry. Numbers are never quoted unless they are in a gate report or in command output pasted beside them. A reviewer reruns the gate; a report that does not reproduce is a failed step.

## 6.1a Bootstrapping the gate (my call)

The gate cannot gate its own construction, so the milestone has phases, like Hamper's P0:

- **Phase 0, measurement foundation, under lighter rules.** Builds the workspace skeleton, `xtask gate` itself, the scorer, the tuning-set scenarios and the fuzz job. Phase 0 steps still need tests, `cargo test`, `fmt` and zero clippy warnings, and are reviewed, but no gate exists yet to print PASS. Phase 0 ends when the reviewer records, in `docs/BASELINE.md`, the git hash of `xtask/` (the scorer is frozen from then on; later changes to it are their own `[scorer]` commits, blocked until the reviewer accepts them, as in Hamper's PLAN.md 0.2 item 8).
- **Checks switch on as capabilities land.** The gate keeps a registry of checks with the commit at which each became active (recorded in `docs/BASELINE.md` by the reviewer). Check 7 activates once `gpu_sim` has its first kernel, check 8 covers each implementation once it exists, check 9 once rendering exists. A check never switches off once active.
- **Held-out scenarios are written outside the repo.** A separate agent session, which takes no part in implementation, writes `churn-2m` and `sparse-4m` to a corpus directory outside the repository (default `~/engine-corpus/held-out/`, overridable by an environment variable), the same arrangement as Hamper's corpus. The gate reads them from there and reads their names from that directory for the scenario-name lint. Workers never open that directory.

## 6.1b Red then green for new APIs (my call)

Most steps in a new codebase add functions, so a test cannot compile on the parent. The gate counts a compile failure on the parent as red only when every compiler error is an unresolved-name error (`E0425`, `E0433`, `E0412`, `E0432`, `E0599`, `E0560`, `E0609`) pointing at items that do not exist on the parent. Any other compile error does not count. A step that changes existing behavior still needs an assertion failure on the parent.

## 6.1c Performance limits before and after the baseline (my call)

Steps that add behavior (steer, interact, culling, churn) necessarily add cost. So the order is: build every benchmark behavior first, with the scorecard reported in every gate run but not enforced. When the behavior set is complete and correct, the reviewer records `scorecard/baseline.json`, and from that commit the 5% per step and 10% cumulative limits are enforced. After the baseline, a step that adds required behavior may be re-baselined only by the reviewer with `--rebaseline`, with the LOG stating the cost and why it is inherent.

## 6.1d Nightly for test tooling only (my call)

Product code builds on stable. `cargo-fuzz` (libFuzzer) and Miri need nightly, so the gate uses one pinned nightly toolchain, recorded in `docs/BASELINE.md`, for those two checks only. No crate may require nightly to build.

## 6.1e Gate disk hygiene (owner request)

Every gate run builds two detached worktrees at `<main repo>/.worktrees/gate-<sha12>`, each about 1 GB with its own `target/`. The gate now cleans up after itself. Under the gate lock, after the report is written (pass or fail), it removes every worktree named exactly `gate-` plus 12 lowercase hex characters except the two this run used (so the next step can reuse the previous candidate as its parent), then runs `git worktree prune` and prints `pruned <k> gate worktree(s)`. Nothing else under `.worktrees/` is touched. `--keep-worktrees` skips the pruning and is for debugging only. Before creating any worktree the gate checks free space on the main repo's filesystem (`df -Pk`); below 10 GiB it prunes all gate worktrees first, and if it is still below 10 GiB it stops with `not enough free disk: <N> GiB free, the gate needs at least 10 GiB`.
