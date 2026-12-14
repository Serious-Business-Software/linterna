# Gate: run tests with every feature on (GF)

Goal: a test that only compiles with a non-default feature (a test file under `#![cfg(feature = "x")]`, or a `#[cfg(feature = "x")]` test) runs in the gate's `red_green`, `tests` and `answer_key` checks, so it can be red on the parent and green on the candidate, and a regression behind a feature fails the gate. The default-features runs, the release run and the minimal-features (`--no-default-features`) build check stay as they are.

Revision 2, after an adversarial review (no closure over `default`, a fail-closed coverage check counted per build context, the override path, the new-feature rule only for tests that must be red).

## What exists (checked 2026-12-14 on `develop` cfb3b0df)

- `red_green` (`xtask/src/gate/checks/red_green.rs`) runs each changed test file with `cargo test -p <package> --test <stem>` (or the crate's one test binary with a `<stem>::` filter) on the parent, with the candidate's test file copied in, then on the candidate. Only the package's default features are on, and `-p` alone unifies no other member's features. This is what bit SV-11 and SV-14b: a test file gated on `linterna`'s `cloud-http` compiled to nothing, so it "passed" on the parent and could not be red.
- `tests` (`checks/tests.rs`) runs `cargo test --workspace` in debug and release; `answer_key` runs `cargo test --workspace --no-fail-fast` on the candidate's source with the parent's test files. A workspace build unifies features across members, dev-dependencies included. Today `cloud_http` dev-depends on `linterna` with `cloud-http`, so `cargo tree --workspace -e features -i linterna` shows `cloud-http` on: these two checks already run `linterna`'s `cloud-http` tests, by accident of another crate's dev-dependency. Nothing makes that hold for the next feature.
- `static` checks `--no-default-features` builds per crate (`minimal_feature_failures`) and runs clippy over the workspace (also unified).
- Features off by default today: only `linterna`'s `cloud-http`. Every other declared feature is in its crate's `default`. No feature is platform-only (iOS code is gated by `target_os`, not by features).

## Design

### The all-on feature set of a package

`gate::features::extra_features(package, skip) -> Vec<String>`, a pure function over one package object of `cargo metadata --no-deps`: every declared feature (implicit optional-dependency features included, as metadata lists them) except `default`, minus `skip` and minus any feature that names a skipped feature directly or through other features, sorted. Turning a default feature on again is harmless, so no closure over `default` is computed (cargo's rules for `x/y`, `x?/y` and implicit features are easy to get wrong, and an over-count would hide a feature from every run).

`skip` is `gate::features::NOT_ON_LINUX: &[(&str, &str)]`, `(package, feature)` pairs that cannot build on the Linux gate (an iOS-only or Windows-only feature). It is empty today. A feature goes on it in a reviewed gate step, with a comment saying why; the minimal and default runs still cover the crate.

Blind `--all-features` is not used: it would turn on a future platform-only feature, and it gives no list to report.

`gate::features::package_extras(root, name)` reads metadata of `root` and returns the extras of the named member (an error when metadata cannot be read or the member is missing, which fails the check closed).

### red_green

Both runs (parent and candidate) add `--features <extras>` to their `cargo test -p` command, with the extras read from each tree's own metadata, so a feature the step adds exists on the candidate run, and a parent run never names a feature the parent lacks (cargo would refuse the command, which would read as a codeless failure).

A step that adds a feature together with a test file gated on it: the parent compiles the file to nothing and its run passes with zero tests. Rule, for a test that must be red only (never an `--allow-protected-edits` file, coverage-only or refactor): when the candidate declares a feature the parent does not and the parent run passed with a libtest summary of zero tests (a `test result: ok.` line and an `N passed` sum of 0, so a `harness = false` target without a summary never counts), the parent result is `MissingSymbols` (the test needs something the parent lacks). The candidate run must then pass with at least one test. A file that runs any test on the parent keeps the usual rule (passing on the parent is not red). Adding a feature edits a protected `[features]` line, so a reviewer sees it either way.

Report: the row names the features used, for example `crates/linterna/tests/x.rs (Assertion; features audio,cloud,cloud-http,gamepad,window)` (every feature but `default`).

### tests and answer_key

After the existing runs, for each workspace member with extras, the check asks cargo which features the workspace run already turned on: `cargo tree --workspace --offline -e features -i <package id> --depth 0 --prefix none -f "{f}"` (the same resolution as `cargo test --workspace`: host target, normal, build and dev edges; the package id from metadata, so a third-party crate of the same name is never meant). Resolver 2 and 3 resolve a crate used as a build or proc-macro dependency separately, so the output can have one line per build context: a feature counts as covered only if every line has it. The call fails closed: a cargo error, no line, or a line that is not a comma-separated feature list makes every extra uncovered (the extra run then happens), never covered. Extras the workspace run did not turn on are "uncovered". For each member with any uncovered extra, one more debug run: `cargo test -p <name> --features <all its extras>` (`--no-fail-fast` in the answer key), in the same target. Its passed count is added to the row, and the row lists those runs, for example `..., 12 passed (linterna, all features)`. A failure fails the row like the workspace run does, with the same failure detail. Members whose extras are all covered get no extra run, and the row says so in one line (`all-on: covered by the workspace run (linterna: cloud-http)`), so a reader can see the features ran.

The release run stays default-features only: release differs from debug in overflow checks and optimizations, not in which code is compiled, and a second release build of a crate is the most expensive thing the change could add.

The override path of the answer key (`--allow-answer-key-failure`) runs the workspace test executables directly and makes no all-on run, so it is refused when a member has uncovered extras, as it already is when the workspace has doc-tests: an allowed failure can never carry a regression behind a feature.

`harness_module_failures` (which module of a harness crate failed) passes the same features when it attributes a failure of an all-on run.

### Cost

- `red_green`: the parent and candidate `-p` builds already differ from the workspace unification; adding the crate's own extras rebuilds that crate and the optional dependencies the features pull in. For `linterna` with `cloud-http` that is `cloud_http` plus `ureq` and `rustls`, which the workspace run of `tests` already built in another target (red_green uses its own). Expected under a minute, only for steps that change a test of a crate that has extras.
- `tests` and `answer_key`: one `cargo tree` per member with features (about a second each, ten members today). Every feature of every member is covered today, so no extra test run: no measurable change. A future uncovered feature costs one debug `cargo test -p` of that crate in each check, and `-p` resolves the crate's dependencies without workspace unification, so for a crate like `linterna` that can rebuild part of the runtime and wgpu stack (minutes, not seconds; the answer key repeats it after its `cargo clean --workspace`). If that happens, the fix is a dev-dependency that turns the feature on in the workspace run (as `cloud_http` does for `cloud-http`), which brings the cost back to zero.
- The new gate tests build small fixture workspaces (no third-party dependencies), each a few seconds.

## Steps

### GF-1: red_green runs each test with its crate's extras

- New `xtask/src/gate/features.rs` (`extra_features`, `package_extras`, `NOT_ON_LINUX`), declared in `gate/mod.rs`.
- `red_green::run_args` takes the features; `run_both` reads extras from the parent and candidate trees, applies the new-feature rule above, and names the features in its row.
- Tests (`xtask/tests/gate_all_features.rs`, new): `extra_features` over metadata JSON (every feature but `default`, the skip list and features that reach a skipped one); and a fixture workspace whose crate has `extra = []` off by default and a test file gated on it that asserts a function's new value: `red_then_green` is red (assertion) on the parent and green on the candidate. On `develop` the fixture case fails (the parent run compiles the file to nothing and passes, so `red_then_green` errors) and the unit cases fail to compile (no `features` module). A second fixture adds the feature in the candidate: red by the new-feature rule; a third where the gated file has a test that passes on the parent stays refused; and an `--allow-protected-edits` file gated on a new feature is not red. The `#![cfg(...)]` strings in fixture sources are built from pieces, as `gate_minimal_features.rs` does, so the new test file holds no crate-level attribute.

### GF-2: tests and answer_key run uncovered extras

- `gate::features::covered(root, name)` (the `cargo tree` call above) and `tests::suite` / `answer_key_keeping` gain the all-on runs.
- Tests (a new file `xtask/tests/gate_all_features_suite.rs`): a fixture member with a gated test that fails, and no other member enabling the feature: the `tests` row fails (on GF-1 it passes). A fixture where a second member dev-depends on the first with the feature: the row passes with no extra run and names the covered feature. A fixture where only a `[build-dependencies]` entry turns the feature on: the extra run happens. The coverage parser over two-line and malformed output. An answer-key fixture where the parent's gated test catches a candidate regression behind the feature fails `answer_key`, and the override is refused while a member has uncovered extras.

Each step edits `docs/LOG.md`. No Cargo.toml, deny.toml or protected test changes, so no `--allow-protected-edits`. Both steps change gate code (`xtask/src/gate`), so they merge before any step that relies on them (lane LS relies on GF-1 only if one of its tests is feature-gated; it is not planned to be).

## Out of scope

- Clippy with extras: clippy runs over the workspace, which today unifies `cloud-http` on. A follow-up can add `cargo clippy -p <name> --features <uncovered>` with the same detection.
- Feature combinations (each extra alone): all-on plus default plus minimal catches what this project has needed.
