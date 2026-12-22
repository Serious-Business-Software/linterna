---
title: "Branching a replay"
weight: 395
description: "The agent branch command and linterna game-branch: re-run a replay beside a copy with a changed config or replaced inputs, find the first tick the two futures part, and read the state differences, with every option and limit."
engine_version: "%%ENGINE_VERSION%%"
---

Take a recorded run, change one thing, re-simulate, and see exactly where and how the two futures part. That answers "did my tweak change anything before tick 900?", "what is different at the moment the ball is served?" and "what if the player had pressed jump at tick 300?". Only a deterministic engine can answer cheaply and exactly, because the unchanged run re-simulates bit for bit. The agent `branch` command does it for a saved replay or an open session, and `linterna game-branch` does it from the command line. To rewind a running game by hand instead, see [Moment links, rewind and branch](moments-and-rewind.md); to ask questions of one replay, see [Asking questions of a replay](replay-queries.md).

## What a change is

The replay is a file, `path` (inside the server's root), or an open `session`'s whole recording (give exactly one; the session is left as it is, and after a `seek` back its recording still holds the future). The change is either or both of:

- `sets`: config overrides, each `<json pointer>=<json value>` as `open` takes them. They are present from tick 0, because a game reads its config only when it starts. A replay saved from a partial config takes overrides of every default field.
- `inputs`: replacement inputs, one `Inputs` object held for `ticks` ticks or a list with one per tick (as `step` takes them, but without `navigate`; activate a widget by key instead). They replace the recorded inputs from tick `at` (default 0) for `ticks` ticks, after which the recorded inputs go on. Held inputs need `ticks` of at least 1, and a list's length is its `ticks`.

Both runs step together to `until` (default the replay's end, at most 1,000,000 ticks). With no change at all, the two runs are the same run. A config change with a later `at` and no `inputs` is refused, since a config starts at tick 0.

```json
{"command": "branch", "path": "runs/a.json", "at": 300, "inputs": {"players": [{"buttons": 1}]}, "ticks": 10, "until": 900, "diff_at": [600]}
```

## Where the futures part

`first_divergence` is the first tick (a state tick, as `seek` takes: one past the tick `verify` would name) where the runs differ, with `what`, or `null` when they agree through `until`. By default the runs are compared by state hash, then by events (`what` is `"hash"` or `"events"`).

That default is too blunt for a config change: games keep their tuning in their state, so a changed config always differs at tick 0. Three options compare chosen parts of the state instead (`what` is `"state"`):

- `watch`: JSON pointers to compare; only these subtrees count.
- `ignore`: JSON pointers never compared.
- `ignore_initial`: also ignore everything that already differs at tick 0, so the tweak is judged by its effects. Tick 0 is always listed in `diffs`, showing what was ignored.

Each of `watch` and `ignore` holds at most 16 pointers. A `watch` pointer that names nothing in either tick-0 state is a `bad_pointer` error, and `ignore_initial` that would ignore all of a `watch` pointer is a `bad_inputs` error.

Here a faster ball first moves differently at tick 46, once the serve delay is over (the replay is the one `save` wrote on [The commands](../agent/commands.md#save)):

```json
{"command": "branch", "path": "left-up.json", "sets": ["/ball_speed=\"14\""], "ignore_initial": true, "until": 120}
```

```json
{"response": "branched", "game": "pong", "at": 0, "until": 120, "base_diverged": null, "first_divergence": {"tick": 46, "what": "state"}, "base_hash": "7641d119d2e21ea8", "branch_hash": "36a3dfea5fdbb543", "diffs": [{"tick": 0, "diff": {"changes": [{"pointer": "/params/ball_speed", "base": 786432, "branch": 917504}, {"pointer": "/speed", "base": 786432, "branch": 917504}], "count": 2, "truncated": false}}, {"tick": 46, "diff": {"changes": [{"pointer": "/ball/0", "base": 11701, "branch": 13651}, {"pointer": "/ball/1", "base": 5904, "branch": 6888}, {"pointer": "/ball_y_ring/0", "base": 5904, "branch": 6888}], "count": 3, "truncated": false}}], "session": null}
```

## The answer

| Field | Meaning |
|---|---|
| `game`, `at`, `until` | The game, the tick the change starts at and the last tick compared. |
| `base_diverged` | `{"tick", "what"}` where this build stops reproducing the recording itself (`null` when it reproduces it all the way), so a difference is not blamed on your change when the replay was already stale. |
| `first_divergence` | `{"tick", "what"}` or `null`, as above. |
| `base_hash`, `branch_hash` | Both runs' state hashes at `until`. |
| `diffs` | The state differences at the divergence and at each `diff_at` tick (up to 16 ticks, none past `until`). |
| `ui_rejected` | The replacement UI actions the branch dropped, as `step` lists them; left out when none. |
| `session` | The id of the kept branch with `keep: true`, else `null`. |

Each entry of `diffs` is `{"tick", "diff"}`, where `diff` holds `changes`, `count` (every change found) and `truncated`. A change is `{"pointer", "base", "branch"}`, listed in the state's document order, at most 64 per diff. A side is left out where the pointer does not exist in that run, and a side whose JSON is over 1 KB is replaced by `{"elided": true, "bytes": n}`.

With `keep: true` the branch also becomes a new session, at `until`, named in `session`: carry on from there with `step`, `state` and `capture`, or `save` it as a new replay. It counts against the 16 open sessions a server allows.

## Limits and errors

| Limit | Value |
|---|---|
| Replay length and `until` | at most 1,000,000 ticks (`limit`) |
| `diff_at`, `watch`, `ignore` | at most 16 entries each (`limit`) |
| Changes per diff | 64; a side over 1 KB is elided |
| Open sessions (with `keep`) | 16 (`limit`) |

Also refused as `bad_inputs`: both or neither of `path` and `session`, `inputs` with a `navigate` action, a change window that is empty or ends past `until`, an `until` past the replay's end and a `diff_at` past `until`. A replay that does not parse, is for a game that is not registered or has inputs, hashes and events of different lengths is a `replay` error, and a config override the game refuses is `bad_config`. Progress is reported every 1,000 ticks and a cancelled `branch` answers only the cancel and keeps no session (see [Errors](../agent/errors.md#errors-of-query-branch-repro-and-goals) and [Long calls, files and one server](../agent/operations.md)).

## From the command line

`linterna game-branch` is the same command with the root at the current directory, printing the `branched` answer as one line of JSON; a refusal exits non-zero and prints the error. It knows the games the `linterna` program registers (without previews), so a game of your own needs the agent `branch` over its own catalog.

```sh
linterna game-branch left-up.json --set '/ball_speed="14"' --ignore-initial --until 120
linterna game-branch runs/a.json --at 300 --inputs jump.json --ticks 10 --diff-at 600 --watch /ball
```

| Flag | Meaning |
|---|---|
| `<REPLAY>` | The replay to branch, inside the current directory. |
| `--at <TICK>` | The tick the change starts at (default 0). |
| `--set <POINTER=JSON>` | A config override, applied from tick 0; repeatable. |
| `--inputs <FILE>` | A JSON file holding the replacement `inputs`: one object, or a list with one per tick. |
| `--ticks <N>` | How many ticks the replacement inputs cover. |
| `--until <TICK>` | The last tick compared (the replay's length by default). |
| `--diff-at <TICK>` | A tick to diff the two states at; repeatable. |
| `--watch <POINTER>` | A JSON pointer to compare; repeatable. |
| `--ignore <POINTER>` | A JSON pointer left out of the comparison; repeatable. |
| `--ignore-initial` | Ignore every pointer that already differs at tick 0. |

Any of `--watch`, `--ignore` and `--ignore-initial` compares states instead of hashes. The command line has no `keep` and no `session`: it branches files. The flags are also in the [Command line reference](../agent/command-line.md#linterna-game-branch).

A replacement `inputs` file for the second command is the inputs object itself:

```json
{"players": [{"buttons": 1}]}
```
