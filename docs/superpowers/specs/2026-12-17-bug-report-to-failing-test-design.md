# From bug report to failing test (lane BR)

The headline promise: a player presses F9, and a developer (or an agent) turns that report into a failing regression test with one command. F-94 and F-95 already save a replay, the state and a screenshot; replay queries (RQ-1, RQ-2) already read a replay's state over time. This lane adds the missing half: a versioned bundle, a command that proves the bundle reproduces bit for bit and writes a test, and the same thing as one agent call.

## The bundle

F9 writes `bundle.json` into the report folder next to the existing files. Its shape, `game::repro::BugBundle`, is versioned and closed (`deny_unknown_fields`):

| field | meaning |
| --- | --- |
| `version` | `BUNDLE_VERSION`, 1. Any other value is refused with `SessionError::Version`. |
| `game` | `Game::NAME`; must equal `replay.game`. |
| `game_version` | `Game::VERSION`, a new trait constant defaulting to `""`; games set it to `env!("CARGO_PKG_VERSION")`. |
| `engine_version` | the `game` crate's version when the report was written. |
| `tick` | the tick the player pressed report, as `Session::tick_index` counts (the state after that many ticks). At most `replay.inputs.len()`. |
| `hash` | the state hash at `tick`, 16 hex digits. |
| `note` | optional text from whoever filed the report; `null` from F9. |
| `replay` | the run's `GameReplay` from tick 0. |

A tick in this lane always means a state index: "tick N" is the state after N ticks, so the report tick and the first diverging tick use the same count.

A version mismatch between the bundle and the running game or engine is a warning, never an error: the question is whether the replay reproduces, and the hashes answer it.

## Reproducing

`game::repro::reproduce::<G>(&bundle)` opens a session from the replay and steps it to `tick`, comparing the hash after every tick with the replay's recorded hash and, at the end, with the bundle's `hash`. The first state whose hash differs ends the run with `Diverged { tick, expected, found }`; otherwise the result is the session at the report tick. This is the check that the report still shows the bug on this build of the game.

A generated test must keep passing after the bug is fixed, when the recorded hashes no longer match, so tests use `state_at` and `expect`, which step the recorded inputs without comparing hashes.

## The generated test

`cargo xtask repro <bundle> --package <pkg> [--bin <bin>] [--expect "<query>"]`, or the agent's `repro` command, writes two files into the package's `tests/` folder and never overwrites anything (a taken name gets `_2`, `_3`, ...):

- `tests/data/bug_<game>_t<tick>.json`: the bundle, pretty-printed.
- `tests/bug_<game>_t<tick>.rs`: the test, which loads the bundle with `include_str!`.

Without `--expect` the test file has two tests:

- `<game>_t<tick>_reproduces` pins the hash at the report tick (`linterna::repro::hash_at`). It shows the report still reproduces; it changes when the game's behavior changes, so delete or re-pin it with the fix.
- `<game>_t<tick>_expected_behavior` reads the state at the report tick and fails with a message telling the developer to replace the failure with the expected behavior. It is red until someone writes down what should have happened.

With `--expect "<pointer> <op> <json>"` (the replay query syntax of `game::query::Condition`, such as `"/alive == true"` or `"/score/0 >= 3"`), the test file has one test, `<game>_t<tick>_meets_expectation`, which calls `linterna::repro::expect::<G>(BUNDLE, "<query>")`. That fails now, naming the pointer, the expected comparison and the actual value, and passes once the bug is fixed. The command evaluates the query when it writes the test and says whether it fails now; a query that already holds still writes the test but warns that it is not a failing test.

The test names its game by `std::any::type_name::<G>()`, which is the type's path in the package's library, such as `samples::dodge::Dodge`. The generated code uses the `linterna` facade, so it targets game crates built on it (every template and sample). A crate whose tests are merged into `tests/suite/main.rs` (F-68) gets the new `#[path]`/`mod` pair appended to its harness, the one harness edit the gate accepts without a reviewer.

## Where the code runs

- `game::repro`: the bundle, `reproduce`, `state_at`, `hash_at`, `expect`, and the test writer (`write_regression`). It is plain Rust with no floats and no I/O besides the writer.
- `runtime::bug_report::write` adds `bundle.json`.
- `linterna::repro` re-exports it and adds `ReproRequest`; `Play::run` with `LINTERNA_REPRO` set runs the request and returns without a window, the same hook `xtask clip` uses.
- `cargo xtask repro` does not link any game: it reads the bundle, finds the package's folder and binary with `cargo metadata`, and runs that binary with `LINTERNA_REPRO` set to the request.
- The agent gains `repro { path, tests?, expect? }`, answered by `reproduced`, through the type-erased registry, so `linterna mcp` serves it as a fifteenth tool. Two existing tests pin the command and tool counts at fourteen (`crates/agent/tests/ui_command_count.rs`, `crates/app/tests/mcp_ui_tool.rs`), so that step needs a reviewer allowance for those two tests, as the clip lane noted (QW-2).

## Proof

- A bundle recorded from Dodge and from the platformer reproduces bit for bit, a tampered input reports the first diverging tick, and a tampered report hash is caught.
- A seeded bug: two test games share a name, one with a bug. A bundle recorded from the buggy one, with an expectation the bug breaks, fails `expect` for the stated reason on the buggy game and passes on the fixed one.
- A generated Dodge test is committed under `crates/samples/tests/`, so it compiles and runs in the normal suite, and a test regenerates it and checks the bytes are identical.
