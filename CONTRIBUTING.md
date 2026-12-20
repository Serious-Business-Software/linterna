# Contributing to Linterna

Thank you for wanting to help. Bug reports, small fixes, tests, docs and new examples are all welcome. For anything larger, such as a new engine feature or a change to how the simulation works, open an issue first so we can agree on the shape before you write code.

## Reporting a bug

Open an issue with what you did, what you expected and what happened. If you hit the bug while playing, press F9: Linterna saves a folder in `bug-reports/` with the run's replay, the state and a screenshot. Attach that folder (or its `replay.json`), and we can replay exactly what you saw.

Security problems go to support@linterna.dev or the repository's *Security* tab (*Report a vulnerability*), not a public issue; see [SECURITY.md](SECURITY.md).

## How changes are made

Linterna is built in small steps, each checked by a merge gate before it lands. The rules are in [docs/PROCESS.md](docs/PROCESS.md); the ones that matter for a pull request are:

- **One step per commit.** A step is one capability or one fix, changed in one place: at most 300 changed lines of engine source (Rust and WGSL outside tests). Split bigger work into several steps.
- **A failing test first.** Each step adds a test that fails before the change and passes after it. A change that only adds coverage, or a refactor that keeps behavior, says so in its plan.
- **Existing test files never change.** Add new tests in new files under `crates/<crate>/tests/`. The gate refuses edits to test files that already exist.
- **The simulation stays deterministic.** Game state is integers and fixed point only: no floats, no unordered maps, no clocks or threads inside a tick. [docs/GUIDE.md](docs/GUIDE.md), "The determinism rules", lists them.
- **No `unsafe` code** outside the two native crates for iOS and Android.
- **New dependencies need approval.** Ask in the issue first; the gate keeps a list of approved crates, and every license must pass `cargo deny check`.
- **A LOG entry.** Each step adds a section to the end of [docs/LOG.md](docs/LOG.md) with its plan, the name of its first failing test and its results.
- **Commit messages** start with the step's id in brackets, such as `[F-03] Add the Q16.16 integer square root`. For an outside change, a maintainer assigns the id; use `[PR]` until then.

Before opening a pull request, run:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
LINTERNA_NO_DEVICES=1 cargo test --workspace
cargo deny check
```

These need the browser target, a GPU or software Vulkan driver, cargo-deny and, on Linux, the audio and gamepad headers; the README's "Build requirements" lists them.

## How pull requests are gated

Open pull requests against `develop`.

The merge gate (`cargo xtask gate`) checks much more than the commands above: that the new test fails on the parent commit and passes on yours, that existing tests are untouched, line limits, approved dependencies, determinism across the benchmark scenarios (including held-out scenarios that are not in this repository), and performance against a recorded baseline. It runs on a private build server, because it needs those held-out scenarios and enough cores to finish in reasonable time. So you cannot run the full gate yourself, and a pull request is not merged by GitHub's checks alone.

What happens instead:

1. A maintainer reviews your pull request and may ask for changes, such as splitting it into steps.
2. When it looks ready, a maintainer runs the gate on your commits and posts the report in the pull request.
3. If the gate passes, a maintainer merges the steps into `develop`. If it fails, the report says why, and you can push a fix.

This makes outside changes slower than we would like. We are honest about it, and we would rather say so than have a pull request wait without explanation.

## Licensing of contributions

Linterna is licensed under either of Apache-2.0 or MIT, at your option. Unless you state otherwise, any contribution you submit for inclusion in Linterna, as defined in the Apache-2.0 license, is dual licensed as above, without any additional terms or conditions.

## Code of conduct

Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md).
