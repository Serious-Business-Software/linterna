---
title: "MCP tools"
weight: 20
description: "The tools the linterna MCP server offers and the parameters of each."
engine_version: "0.22.0"
---

This page is generated from the running server's tool list, so it matches this version exactly.

## What the server tells a client

Linterna runs deterministic games headlessly. Call `games` to list them and `schema` for a game's config and its default. `open` starts a session (ids s1, s2, ...) at tick 0. `step` advances it: `inputs` is one {"players": [...]} object held for every tick, or an array of them, one per tick; `players` lists one to four players (the rest are idle), each with optional `axis` [x, y] (each -1..=1, default [0, 0]) and `buttons` (default 0), an optional `mouse` object (`pos`, `buttons`, `wheel`), and an optional `aim` array of four slots, each null or [x, y] in -32767..=32767 with positive right and up (a stick aim; [0, 0] records as null). `state` reads the state, whole or at a JSON pointer such as /paddle_y/0; `hash` gives the tick and state hash; `capture` renders a PNG and returns its path. `fork` copies a session, `seek` moves one to any recorded tick (stepping after seeking back replaces the future), `save` writes its replay (pass `compact: true` for compact single-line JSON instead of pretty-printed JSON), `load` verifies the replay through the requested tick before opening a session, and `verify` checks the whole replay and reports the first tick that differs. `branch` re-runs a replay (a `path` or an open `session`) beside a copy with its config changed by `sets` and/or its inputs replaced from tick `at`, and reports the first tick they differ and diffs of named state; a config change needs `watch`, `ignore` or `ignore_initial` to be judged by its effects, since games keep their tuning in their state. `repro` turns a bug report (a report folder or its bundle.json) into a regression test in a tests folder: it checks the report reproduces bit for bit, then writes a test that pins its hash, or with `expect` (a query such as "/alive == true") one that asserts it at the report tick and fails until the bug is fixed. `close` ends a session. `ui` lists a session's widgets (role, id, rectangle, text, value, flags); an inputs object drives them with an optional `ui` action such as {"activate": "menu.play"} (a widget named by key or key#index) or {"navigate": "down"}, `step` answers list any dropped action in `ui_rejected`, and an optional `max_events` caps returned events (omitted extras are counted in `events_omitted`). `goals` evaluates or tunes a goals file (by `path` or inline as `goals`) with a game's bots (listed by `games`) and answers with the report's goal table and kept replays, which `load` opens at their `tick`. `query` asks questions of a replay file, such as {"changed": "/scores"} for every tick a value changed or {"stuck": {"pointer": "/pos", "seconds": 5}} for where a value stayed put (also `when`, `events`, `values`, and `probes` for the decision details a game publishes), and answers with ticks and values and a summary. `tool` lets the user tune values by hand: it opens a panel of sliders in their running game and tells you what they changed. Every path resolves inside the server's root. Errors name the problem and list the valid choices.

## games

List the registered games.

No parameters.

## schema

A game's config JSON schema and its default config.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `game` | string | yes |  |

## open

Open a session on a game with a seed, a config and `--set` overrides.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `config` | any | no |  |
| `game` | string | yes |  |
| `seed` | integer | yes |  |
| `sets` | array | no |  |

## step

Run a session forward some ticks, with inputs held or given per tick, and optional `max_events` cap.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `inputs` | StepInputs | no |  |
| `max_events` | integer or null | no | Maximum number of events to return in the answer; extra events are omitted and counted in events_omitted. Omit or pass null for no cap. |
| `session` | string | yes |  |
| `ticks` | integer | yes |  |

## seek

Move a session to a tick, replaying its recorded inputs.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `session` | string | yes |  |
| `tick` | integer | yes |  |

## state

A session's state as JSON, or the part a JSON pointer names.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `pointer` | string or null | no |  |
| `session` | string | yes |  |

## capture

Render a session's frame to a PNG and describe what was drawn.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `camera_3d` | CaptureCamera3d or null | no | Optional 3D camera override (active, bookmark, look_at, orbit, frame_ids, or sheet_4up for a 2x2 multi-view contact sheet). Omit or pass null for the session's active camera. |
| `dir` | string or null | no |  |
| `pass` | CapturePassArg or null | no | Optional 3D diagnostic pass (color, depth, normal, id, wireframe, clusters, detail_levels, colliders, or navmesh). Omit or pass null for color. |
| `session` | string | yes |  |
| `size` | array | yes |  |

## inspect_3d

Inspect 3D pixels (hit draw id, world position, depth, normal) and target visibility/occlusion.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `camera_3d` | CaptureCamera3d or null | no |  |
| `pixels` | array | no |  |
| `session` | string | yes |  |
| `size` | array or null | no |  |
| `targets` | array | no |  |

## spatial_check

Verify 3D grounding, intersections, framing, and landmark reachability checks.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `checks` | array | no |  |
| `session` | string | yes |  |

## hash

A session's tick and state hash.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `session` | string | yes |  |

## fork

Copy a session into a new, independent one.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `session` | string | yes |  |

## save

Write a session's replay to a file, optionally as compact single-line JSON with `compact: true`.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `compact` | boolean or null | no | Write compact single-line JSON instead of pretty-printed JSON. Omit or pass false or null for pretty-printed JSON. |
| `path` | string | yes |  |
| `session` | string | yes |  |

## load

Verify a replay up to a tick or its end and open the session.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `path` | string | yes |  |
| `tick` | integer or null | no |  |

## verify

Re-run a replay file and report the first tick that differs.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `path` | string | yes |  |

## branch

Rewind, change, branch: re-run a replay (a file by `path`, or an open `session`'s recording) beside a copy with its config changed by `sets` (from tick 0) and/or its inputs replaced from tick `at` for `ticks` ticks, to `until`, and report the first tick the two runs differ and diffs of their states at the divergence and at `diff_at`. `watch` and `ignore` (JSON pointers) or `ignore_initial` judge the runs by chosen state instead of the whole state's hash, which a config change needs to be judged by its effects. `keep` keeps the branch as a new session.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `at` | integer | no |  |
| `diff_at` | array | no |  |
| `ignore` | array | no |  |
| `ignore_initial` | boolean | no |  |
| `inputs` | StepInputs or null | no |  |
| `keep` | boolean | no |  |
| `path` | string or null | no |  |
| `session` | string or null | no |  |
| `sets` | array | no |  |
| `ticks` | integer or null | no |  |
| `until` | integer or null | no |  |
| `watch` | array | no |  |

## repro

Turn a bug report (an F9 report folder or its bundle.json) into a regression test: check it reproduces bit for bit, then write `bug_<game>_t<tick>.rs` and its bundle into `tests` (default `tests`). With `expect`, a replay query such as "/alive == true", the test asserts it at the report tick and fails until the bug is fixed; without, it pins the report's hash and asks for the expected behavior.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `expect` | string or null | no |  |
| `path` | string | yes |  |
| `tests` | string or null | no |  |

## close

Close a session.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `session` | string | yes |  |

## ui

List a session's widgets: one line each with its role, id, rectangle, text, value and flags, laid out for the default host or the `env` given, and the warnings laying them out gave.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `env` | UiEnvArgs or null | no |  |
| `session` | string | yes |  |

## goals

Design by goals: `evaluate` a goals file's base config with its bots, or `tune` its parameters toward its goals, writing the report under `.linterna/goals/` in the root. Give the file by `path` or the document inline as `goals`. At most 20,000 runs (held-out reserve included); larger budgets belong to `linterna goals`.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `action` | GoalsAction | yes |  |
| `goals` | any | no |  |
| `path` | string or null | no |  |

## query

Ask questions of a recorded replay: re-run it from tick 0, checking every tick's hash and events against the recording, and answer each question with its matches (ticks and values) and a one-line summary. `from` and `to` bound the state ticks observed (the whole replay by default). See the replay-queries contract.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `from` | integer or null | no |  |
| `path` | string | yes |  |
| `questions` | array | yes |  |
| `to` | integer or null | no |  |

## tool

Let the user tune a game's values by hand: opens a small panel of sliders, numbers, toggles and choices in their running game, live as they drag, and their Done writes the game's config file. Use it when the user wants to adjust or try values themselves. `open` a new `tool` as `name`, or a saved one by `name` alone. Then ask for the `result` once the user says they are done: its status and the values they changed. `list` the saved tools (of one `game`), `close` or `delete` one, and read or change the panel's look with `prefs`.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `action` | ToolAction | yes |  |
| `dir` | string or null | no | The folder the game gives to `Play::tools`, inside the root, which is the default. |
| `game` | string or null | no | For `list`: only this game's tools. |
| `name` | string or null | no | The tool's name: 1 to 48 of a-z, 0-9 and -, starting with a letter. For all actions but `list` and `prefs`. |
| `prefs` | any | no | For `prefs`: the fields to change of `side` (left, right), `width` (240 to 640), `text_scale` (100, 125, 150, 200), `theme` (a theme file under `dir`), `number_style` (slider, stepper) and `pause_on_open`. Null resets a field. Without `prefs` it only reads them. |
| `tool` | Tool or null | no | For `open`: a new tool, or a new version of the one saved as `name`. |
| `window` | string or null | no | For `open`, `result` and `close`: which window, when several are open. |
