---
title: "Errors"
weight: 30
description: "What a failed agent command returns (a code, a message and the valid choices), and every error code with when it happens."
engine_version: "%%ENGINE_VERSION%%"
---

This page lists what a failed agent command returns and every error code. An error has a `code`, a `message` that names the problem, and `valid`, the choices that would have worked (empty when none apply). The REPL answers `{"ok": false, "error": {...}}`; over MCP it is a tool result with `isError: true`, whose text is the code, a colon, the message and the valid choices (`unknown_session: unknown session "s9" (valid: s1, s2)`) and whose structured content is the error object (each tool's output schema accepts either its response or this error object, so clients that check structured content against the schema accept both); the library returns `Err(AgentError)`. A call to a tool name that does not exist is not one of these errors: the MCP server refuses it with an invalid-parameters protocol error that lists the tool names.

```text
{"command": "state", "session": "s9"}
  -> {"code": "unknown_session", "message": "unknown session \"s9\"", "valid": ["s1", "s2"]}
{"command": "state", "session": "s1", "pointer": "/ball/x"}
  -> {"code": "bad_pointer", "message": "pointer \"/ball/x\": no \"x\" under \"/ball\", the deepest valid prefix", "valid": ["0..2"]}
```

| Code | When |
|---|---|
| `unknown_game` | No registered game has that name; `valid` lists the games |
| `unknown_session` | No open session has that id (it was never opened, or was closed); `valid` lists the open ids |
| `bad_pointer` | The pointer misses. The message names the deepest prefix that exists; `valid` lists its keys for an object, or `"0..N"` for an array of N items (so `"0..2"` means indices 0 and 1). A `branch` `watch` or `ignore` pointer that does not start with `/` (and is not empty) is refused the same way, and so is a `watch` pointer that names nothing in either tick-0 state (`valid` lists the top-level keys) |
| `bad_config` | A config or override value the game refuses, named in the message (for `branch` also the changed config); for `goals`, a goals document that does not parse or has problems, or a bot the game does not have (`valid` lists the game's bots) |
| `bad_inputs` | Every malformed command: JSON that does not parse, a missing or unknown command name (`valid` lists the names), a missing or mistyped field, inputs of neither shape (an object, or an array of objects), an unknown input field, no players or more than four, a `navigate` that is not `up`, `down`, `left` or `right`, a `ui` env value that is not allowed (`valid` lists the text sizes), or a per-tick list whose length is not `ticks`; the commands in the next section add their own |
| `limit` | `step` over 1,000,000 ticks or past session tick 10,000,000, `seek` past tick 10,000,000, `verify` or `query` of more than 10,000,000 ticks, a `query` that reads state over more than 1,000,000 ticks, `load` past 1,000,000 ticks, a `branch` of a replay or to an `until` over 1,000,000 ticks or with more than 16 `diff_at`, `watch` or `ignore` entries, a `goals` over 20,000 runs or 72,000,000 simulated ticks, or an `open`, `fork`, `load` or kept `branch` while 16 sessions are open |
| `replay` | A replay file that does not parse (reported by path, line and column only), has another version (or version 2 without a launch context, or 1 with one), names a game that is not registered, or is shorter than the `load` tick; a replay whose inputs, hashes and events differ in length (`load`, `verify`, `query` and `branch`); a malformed hash, checked only up to the requested state tick for `load`; a replay requiring content packs unavailable to the agent; a `load` whose replay diverges within the requested prefix (the message uses the zero-based input index, as `verify` does); a `seek` past the session's recording; a `query` whose replay differs from its recording (the message names the first state tick that differs, one past the tick `verify` reports); a `repro` of a file that is not a bug report or replay, of a game that is not registered, or of a report with another version; or a `goals` run that panicked, gave a different record when run again or had a condition that could not be evaluated |
| `capture` | The headless GPU could not render the frame |
| `io` | A file could not be read or written, a `repro` could not write its test, or a `goals` folder holds a different report |
| `path` | A path outside the root (`valid` lists the root), one that cannot be resolved, a `save` path not ending in `.json`, or a `save` over a file that is not a replay. This covers every path in a command: `load`, `verify`, `query`, `branch`, `repro` (the report and its `tests` folder), `goals`, and the `dir` of `capture` and `tool` |
| `no_window` | `tool` found no running window of the game to ask. The message says how to start one, whether the tool was saved, and which folder was looked in |
| `cancelled` | The call was cancelled (see below) |

## Errors of query, branch, repro and goals

These four commands check their request before any work and name the field. Every one of the following is `bad_inputs` unless another code is given.

- `query`: not 1 to 32 questions. A question names its field by path, such as `questions[2].changed` or `questions[0].stuck.seconds`: a `name` that is empty, over 64 characters or already used, a question that gives none or more than one kind, a pointer that does not start with `/` (the whole state `""` is refused except in `values`), a condition that does not parse, `for_ticks` without `when` or outside 1 to 10,000,000, a `stuck` with both or neither of `seconds` (1 to 3600) and `ticks` (1 to 10,000,000), `values` with 1 to 16 pointers and 1 to 64 increasing ticks outside those counts or not increasing, and an empty `events` or `probes` `kind`. Also a `to` past the replay's end, a `from` after `to`, a `values` tick outside `from` to `to`, and an ordered comparison (`<`, `<=`, `>`, `>=`) on a state value that is not an integer (the message names the question and the tick). A query that reads state over more than 1,000,000 ticks is a `limit` error, and one whose replay no longer matches its recording is a `replay` error (see [Asking questions of a replay](../build/replay-queries.md#limits)).
- `branch`: both or neither of `path` and `session`; replacement `inputs` with a `navigate` action; held inputs without `ticks`, or `ticks` without inputs, or a `ticks` that is not a list's length; a change window that is empty or ends past `until`; an `until` past the replay's end; a config change with a later `at` and no `inputs`; a `diff_at` past `until`; an `ignore_initial` that ignores all of a `watch` pointer. A replay or `until` over 1,000,000 ticks, or more than 16 `diff_at`, `watch` or `ignore` entries, is `limit`; a `watch` or `ignore` pointer that does not start with `/`, or a `watch` that names nothing in either tick-0 state, is `bad_pointer`; a config override the game refuses is `bad_config`.
- `repro`: an `expect` that does not parse, or that can never hold at the report tick (its pointer is missing from the state, or `==` compares with a value of another JSON type): the test would fail even once the bug is fixed, so nothing is written. A report that is not a bug report or replay, names a game that is not registered or has another version is `replay`.
- `goals`: both or neither of `path` and `goals`. A document that does not parse or fails the goals format's checks, or names a bot the game does not have (`valid` lists its bots), is `bad_config`. More than 20,000 runs (the held-out reserve of a tune included) or 72,000,000 simulated ticks is `limit`. A report folder that already holds a different report is `io`.
