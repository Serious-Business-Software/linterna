---
title: "The commands"
weight: 20
description: "Every agent command with its JSON request and answer: games, schema, open, step, state, hash, capture, inspect_3d, spatial_check, fork, seek, save, load, verify, query, repro, ui, goals, branch, tool and close, run in order on one fresh server."
engine_version: "%%ENGINE_VERSION%%"
---

This page lists 21 agent commands in the order a session uses them, each with a request and the answer the program gives. The examples run in order on one fresh server with the Pong game (see [The agent interface](overview.md) for the front ends and the REPL line protocol); the hashes shown are the real ones. Parameters of every MCP tool are in [MCP tools](mcp-tools.md), and the failure codes in [Errors](errors.md). The commands that work on a saved replay or a bug report (`query`, `repro` and `branch`) are explained in full on [Asking questions of a replay](../build/replay-queries.md) and [From a bug report to a failing test](../build/bug-report-to-test.md); this page shows each once.

## games

Lists the registered games: for each, its `name`, its `tick_rate` (ticks per second), a one-line description and, for a game that has goal bots, `bots`: each bot's `name` and an `about` line (the bots the `goals` command plays with; a game without any leaves `bots` out). The `linterna` program registers `pong` and `lantern`; `--previews` adds more (see [The agent interface](overview.md#register-the-mcp-server)).

```json
{"command": "games"}
```

```json
{"response": "games", "games": [{"name": "pong", "tick_rate": 60, "description": "Pong for two players; each paddle is a human or a bot", "bots": [{"name": "pong-tracker", "about": "follows the ball with its paddle (slot 0 is the left paddle, 1 the right; set that player to human)"}]}, {"name": "lantern", "tick_rate": 60, "description": "Lantern: find the exit of a dark maze by lantern light; running is fast but noisy, and wanderers follow noise (set /bot=true for a simple bot)", "bots": [{"name": "lantern-pathfinder", "about": "walks the shortest path to the exit and steps back from a visible wanderer (set /bot to false)"}]}]}
```

## schema

A game's config as a JSON Schema, and its default config. Use it before `open` to see which values `config` and `sets` may change.

```json
{"command": "schema", "game": "pong"}
```

```text
{"response": "schema", "schema": {"$schema": "https://json-schema.org/draft/2020-12/schema", "properties": {"ball_speed": {...}, ...}, ...},
 "default_config": {"ball_speed": "12", "ball_speed_max": "26", "ball_speed_step": "0.75", "bot_reaction_ticks": 8, "bot_speed": "9",
                    "p1": "human", "p2": "bot", "paddle_speed": "16", "serve_delay_ticks": 45, "win_score": 7}}
```

## open

Starts a session at tick 0 from a game, a `seed` (a whole number from 0 to 4294967295), an optional whole `config` (the default when omitted) and `sets`, overrides applied in order, each `<json pointer>=<json value>` (for example `"/p1=\"bot\""`). A bad value is a `bad_config` error naming the override. One engine keeps at most 16 sessions open at once: `open`, `fork`, `load` and a `branch` with `keep` past that are a `limit` error until a `close` makes room.

```json
{"command": "open", "game": "pong", "seed": 1}
```

```json
{"response": "opened", "session": "s1", "tick": 0, "hash": "cf84ae67a9c9bf2a"}
```

## step

Advances a session by `ticks` (at most 1,000,000 per call, and never past tick 10,000,000 in all, the furthest tick `seek` and `verify` reach; a step that would pass it is a `limit` error and changes nothing). `inputs` is one `Inputs` object held for every tick, or an array with exactly one per tick; omitted, every player is idle. The answer lists every event the game emitted during the step, in order. A long step of a busy game returns a long answer. Pass `max_events` to cap the list; the number left out is in `events_omitted`. When a UI action is dropped before its tick (for example the widget is unknown, disabled, out of the open dialog's scope or of the wrong kind, or the game declares no widgets), the answer also has `ui_rejected`, a list of `{"tick": 12, "reason": "disabled"}` with the tick the action was given for; it is left out when nothing was dropped. The reasons are `no_tree` (the game declares no widgets), `unknown`, `disabled`, `out_of_scope`, `wrong_role`, `bad_value`, `same_slot`, `empty` and `not_accepted`. Here the left paddle is held up for 600 ticks (ten seconds):

```json
{"command": "step", "session": "s1", "ticks": 600, "inputs": {"players": [{"axis": [0, 1]}]}}
```

```json
{"response": "stepped", "tick": 600, "hash": "c77618a6943dd143", "events": [{"kind": "paddle_hit", "id": 1, "value": 835584}, {"kind": "score", "id": 1, "value": 1}, {"kind": "score", "id": 1, "value": 2}, {"kind": "score", "id": 1, "value": 3}]}
```

## state

Reads the state at the session's tick: the whole state when `pointer` is omitted or `""`, or the part a JSON pointer (RFC 6901) names. `"/"` is not the whole state: it names the key `""`. Here `paddle_y` holds the left and right paddles' heights:

```json
{"command": "state", "session": "s1", "pointer": "/paddle_y"}
```

```json
{"response": "state", "tick": 600, "value": [491520, -148000]}
```

## hash

The session's tick and hash, without changing anything.

```json
{"command": "hash", "session": "s1"}
```

```json
{"response": "tick", "tick": 600, "hash": "c77618a6943dd143"}
```

## capture

Renders the session's current frame to a PNG at `size` (width, height) and returns its path and a short text description of what was drawn (each draw item's id and bounds). Colour captures apply the game's render plan and registered shaders. The file is `<dir>/<session>-t<tick>.png`; `dir` defaults to `<root>/.linterna/captures`. The image bytes are not sent back: read the file. In a 3D game, the optional `camera_3d` looks from another place and `pass` draws depth, normals, ids, colliders or the navigation mesh: see [Pictures from anywhere](../3d/checking.md#pictures-from-anywhere).

Capture needs a GPU (any Metal, Vulkan or DirectX device, or a software one); without one the command fails with the `capture` error. Only games registered with the program can be opened here; any other game takes the same screenshot from its own tests or examples with `linterna::screenshot` (see [Screenshots without a window](../build/screenshots.md)).

A game in its own repository can serve these same commands over its own catalog: the `app` crate has `app::Catalog` (built with `Catalog::new().game::<MyGame>(config_json, description)`) and `app::tool::main(catalog)`, which runs the engine's command line, `repl`, `mcp` and `game-capture` included, over that catalog. You write that small `main` yourself; the starter does not include one.

```json
{"command": "capture", "session": "s1", "size": [640, 360]}
```

```text
{"response": "captured", "path": "<root>/.linterna/captures/s1-t600.png", "size": [640, 360],
 "description": "14 draw items; id 1: x 496.75..497.25, y 518.00..521.00; id 2: x 526.75..527.25, y 508.24..511.24; ..."}
```

## inspect_3d

Queries exact pixel picks (`draw_id`, `world_pos`, `depth`, `normal`) and per-target visibility (`bbox`, `projected_pixels`, `visible_pixels`, `visible_fraction`, and ranked `blockers`) on the current frame (`size` defaults to `[320, 180]`, optional `camera_3d` overrides the camera). When called on a pure-2D session with no 3D content, it returns `has_3d: false` with `hit: null` picks and an empty `visibility` list.

```json
{"command": "inspect_3d", "session": "s1", "pixels": [[160, 90]], "targets": [1]}
```

```json
{"response": "inspected_3d", "tick": 600, "has_3d": false, "size": [320, 180], "picks": [{"pixel": [160, 90], "hit": null}], "visibility": []}
```

## spatial_check

Evaluates automated 3D spatial rules (`"grounding"`, `"intersections"`, `"framing"`, `"reachability"`, `"reachability_with_size"`, `"reachability_with_profile"`; defaults to grounding and intersections when `checks` is empty or omitted). Like `verify`, `spatial_check` keeps its own `ok` field in REPL JSON answers so a failing check answers `{"ok": false, "response": "spatial_checked", ...}` with no `error`. Use `reachability_with_size` with `from_landmark`, `to_landmark`, `height` and `radius` to check the route for a custom character size. Use `reachability_with_profile` with the same parameters plus `max_step` in world units and `max_slope_degrees` for custom movement limits. When called on a pure-2D session with no 3D content, it returns `has_3d: false`, `ok: true`, and `findings: []`.

```json
{"command": "spatial_check", "session": "s1"}
```

```json
{"response": "spatial_checked", "tick": 600, "has_3d": false, "ok": true, "findings": []}
```

How to use both on a real 3D game: [Check a 3D game without looking](../3d/checking.md).

## fork

Copies a session, history included, into a new independent session at the same tick, so you can try two things from one moment.

```json
{"command": "fork", "session": "s1"}
```

```json
{"response": "opened", "session": "s2", "tick": 600, "hash": "c77618a6943dd143"}
```

## seek

Moves a session to any tick it has recorded, backward or forward (from 0 to the furthest tick it has stepped to), by replaying its recorded inputs from the nearest snapshot. A tick past the recording is a `replay` error, and one over 10,000,000 a `limit` error. Seeking back keeps the recorded future until the next `step`, which replaces it; a `save` before that step writes the whole recording. Other sessions, forks included, are never affected.

```json
{"command": "seek", "session": "s2", "tick": 0}
```

```json
{"response": "tick", "tick": 0, "hash": "cf84ae67a9c9bf2a"}
```

Per-tick inputs: the fork, now at tick 0, holds the left paddle down for one tick, then lets go.

```json
{"command": "step", "session": "s2", "ticks": 2, "inputs": [{"players": [{"axis": [0, -1], "buttons": 0}, {"axis": [0, 0], "buttons": 0}, {"axis": [0, 0], "buttons": 0}, {"axis": [0, 0], "buttons": 0}]}, {"players": [{"axis": [0, 0], "buttons": 0}, {"axis": [0, 0], "buttons": 0}, {"axis": [0, 0], "buttons": 0}, {"axis": [0, 0], "buttons": 0}]}]}
```

```json
{"response": "stepped", "tick": 2, "hash": "01988504d1730d11", "events": []}
```

## save

Writes a session's replay (game, config, seed, and every tick's input, hash and events) to `path`, which must end in `.json`. It overwrites only a file that is already a game replay. Saves are pretty-printed JSON by default (about 500 bytes per tick); pass `"compact": true` for single-line JSON.

```json
{"command": "save", "session": "s1", "path": "left-up.json"}
```

```json
{"response": "saved", "path": "<root>/left-up.json", "ticks": 600}
```

## load

Opens a new session from a replay file, stepped through its recorded inputs to `tick` (the end of the replay when omitted). A replay of a launched session (version 2, with a `launch` field holding the date, capabilities, entry and profile it started with) opens with that context, so it runs as it was recorded; version 1 replays have no context. Replays that require content packs are refused. It steps at most 1,000,000 ticks, so a replay longer than that loads only with a `tick` of at most 1,000,000; without one it is a `limit` error. `load` checks the hash and events for each step through the requested state tick. A mismatch returns a `replay` error with the zero-based input index of the first mismatching step and opens no session. It requires equal input, hash and event counts, and parses only the hashes it needs. Use `verify` to check the whole replay without opening a session.

```json
{"command": "load", "path": "left-up.json", "tick": 300}
```

```json
{"response": "opened", "session": "s3", "tick": 300, "hash": "eda23cc42cf3c719"}
```

## verify

Re-runs a replay file from tick 0 and compares every tick's hash and events with the recorded ones. Like `load`, it starts from the replay's launch context when it has one. `ok` is `true` when all match; otherwise `tick` is the first tick that differs and `what` is `"hash"` or `"events"`. A replay of more than 10,000,000 ticks is a `limit` error. Every recorded hash is read before the re-run starts, so a malformed hash anywhere is a `replay` error, even after a tick that diverges. A replay that diverges is still a successful command: it is not an error, and in the REPL its answer's `ok` is `false` with no `error`.

```json
{"command": "verify", "path": "left-up.json"}
```

```json
{"response": "verified", "ok": true, "tick": null, "what": null}
```

## query

Asks questions of a saved replay without anyone watching it: where a value stayed put, every tick it changed, when a condition held, which events fired. It re-runs the replay from tick 0, checks every tick's hash and events against the recording, and answers each question with its matches and a one-line summary. A replay that no longer matches its recording answers nothing: it is a `replay` error. Ticks in answers are state ticks, the ones `load`, `seek` and `hash` use, so `load` at a reported tick opens that moment. `questions` lists 1 to 32 questions, each with an optional `name` and one of the kinds `changed`, `stuck`, `when`, `events`, `values` and `probes`; `from` and `to` limit the ticks observed. Every kind, field and limit is on [Asking questions of a replay](../build/replay-queries.md). Here, every tick the score changed in the replay saved above:

```json
{"command": "query", "path": "left-up.json", "questions": [{"name": "score", "changed": "/scores"}]}
```

```json
{"response": "queried", "game": "pong", "ticks": 600, "tick_rate": 60, "from": 0, "to": 600, "results": [{"name": "score", "kind": "changed", "count": 3, "truncated": false, "matches": [{"tick": 308, "before": [0, 0], "after": [0, 1]}, {"tick": 435, "before": [0, 1], "after": [0, 2]}, {"tick": 566, "before": [0, 2], "after": [0, 3]}]}], "summary": "score: 3 changes, ticks 308..566"}
```

## repro

Turns a bug report into a regression test. `path` is an F9 report folder, its `bundle.json`, or a plain replay (such as one `save` wrote), which counts as a report at its last tick. It re-runs the report to its tick and checks every state's hash; when one differs, `reproduced` is `false`, `diverged_at` is that tick and nothing is written. Otherwise it writes `bug_<game>_t<tick>.rs` and `data/bug_<game>_t<tick>.json` into `tests` (default `tests`, inside the root), never overwriting a file. Without `expect` the test pins the report's hash and asks for the expected behavior; with `expect`, a replay query such as `"/alive == true"`, it asserts the query at the report tick, so it fails until the bug is fixed, and `fails_now` says whether it fails now. `message` says all of it in words, and `warnings` lists version differences between the report and this build. The test calls the `linterna` facade (`linterna::repro`), so `message` also warns when `tests` is not a package's `tests/` folder or its package does not depend on `linterna` (the example below runs in an empty root, so it warns). The test names the game by `std::any::type_name`, its defining path, so a game type defined in a private module and re-exported elsewhere, or defined in a binary, needs that line of the test edited. The whole workflow is on [From a bug report to a failing test](../build/bug-report-to-test.md).

```json
{"command": "repro", "path": "left-up.json", "tests": "crates/pong/tests"}
```

```json
{"response": "reproduced", "game": "pong", "tick": 600, "hash": "c77618a6943dd143", "reproduced": true, "diverged_at": null, "test": "<root>/crates/pong/tests/bug_pong_t600.rs", "data": "<root>/crates/pong/tests/data/bug_pong_t600.json", "fails_now": null, "message": "the pong bug report at tick 600 reproduces bit for bit (hash c77618a6943dd143); wrote bug_pong_t600.rs and data/bug_pong_t600.json\nwarning: the tests folder is not the tests/ folder of a package, so cargo will not build the test there\nedit its expected_behavior test to say what should have happened", "warnings": []}
```

## ui

Lists a session's widgets (the menus, panels, dialogs and inventories a game declares with `Game::ui`) as a headless host lays them out: the default theme, no string tables (a text key shows as `[missing: key]`) and the game's camera. `widgets` has one line per widget in tree order, indented by depth: its role, its id in hex, its rectangle on the game's virtual screen (1280 by 720 for a landscape game) as `x,y wxh`, the text it shows, its value (`=on`, a slider's `=0.5 in 0..1`, a slot's `=sprite/frame xcount` or `=empty`), a tooltip as `tip="..."`, and the flags `focused`, `held` (a slot picked up), `disabled`, `selected` and `hidden` (scrolled out of view). `warnings` lists what laying it out found, such as a missing string key. An optional `env` lays it out for another player: `text_scale` (100, 125, 150 or 200), `contrast` (`normal` or `high`), `locale` (a tag such as `pt-BR`), `safe_area` (`[top, right, bottom, left]` insets in virtual pixels) and `last_input` (`keyboard_mouse`, `touch` or `controller`, which picks the prompts shown). Of the games that come with the `linterna` program, only the preview `tactics` declares widgets. For a game without any the list is empty (`"widgets": ""`):

```json
{"command": "ui", "session": "s1"}
```

```json
{"response": "ui", "tick": 600, "warnings": [], "widgets": ""}
```

A game that declares a title screen with five buttons lays out like this (the text is shown as the game's English strings give it; without string tables the same lines show `[missing: key]`). This sample is the engine's own UI test fixture, not a game you can open with the program:

```text
screen #13da3c99 507,150 266x420
  column 507,150 266x420
    label 531,166 218x40 "Lantern Tactics"
    label 536,214 207x30 "Welcome back, Ada"
    button #b1aa8333 592,252 96x54 "Play" focused
    button #7cc31828 572,314 136x54 "Settings"
    button #a704874f 566,376 148x54 "Inventory"
    button #237e60a3 542,438 195x54 "Change name"
    button #590e1136 592,500 96x54 "Quit"
```

Drive the widgets through `step`. An inputs object's `ui` holds one action for that tick, in the recorded forms: `{"focus": id}`, `{"activate": id}`, `{"alternate": id}` (a right click or long press), `{"set": [id, value]}` (a toggle, slider or tabs), `{"move": [from, to]}` (a slot's item dropped on another slot), `{"text": [id, "chunk", last]}` (up to 23 bytes of committed text) and `"back"`. Wherever an id goes, the widget may be named by its key instead, `"menu.play"` or `"bag.slot#3"` (the key, then `#` and the index, 0 when left out); the name is turned into the id before stepping, so the replay records the id. `{"navigate": "down"}` (or `up`, `left`, `right`) moves the focus as an arrow key would from the current focus, resolved on the headless layout each tick and recorded as the `focus` action it gives (nothing when there is nowhere to go):

```text
{"command": "step", "session": "s1", "ticks": 1, "inputs": {"players": [{}], "ui": {"activate": "menu.play"}}}
{"command": "step", "session": "s1", "ticks": 2, "inputs": [{"players": [{}], "ui": {"navigate": "down"}}, {"players": [{}], "ui": {"activate": "menu.quit"}}]}
```

`capture` draws the widgets over the frame as they look once settled, with the default theme.

## goals

Design by goals: plays a game many times with one of its goal bots (`games` lists them) at the skill profiles a goals file names, and measures its goals (see [Design by goals](../build/design-by-goals.md)). `action` is `evaluate` (the file's base config, on `budget.runs_per_eval` runs per profile) or `tune` (searches the file's `params` toward its goals within `budget.max_runs`). Give the file as `path`, inside the root, or the document inline as `goals`, and exactly one of the two. The report, its kept replays, heat maps and curves are written to `.linterna/goals/<name>-<digest>/` under the root, `<name>` being the file's name without `.goals.json` (the game's name after `inline-` for an inline document, as `inline-pong`) and `<digest>` the evaluation's, so the same call writes the same folder; a folder holding a different report is refused (`io`). The answer is the report's path, its goal table (each goal's result `after`, and `before` for a tune's base), why a tune stopped (`stop`, null for an evaluation), the kept replays (`load` one at its `tick` to open the moment it shows) and the report's warnings; it carries no timing. A call may spend at most 20,000 runs (the held-out reserve of a tune included) and simulate at most 72,000,000 ticks (its runs times the file's tick limit); a bigger budget is a `limit` error, and `linterna goals` on the command line takes larger ones. A novice tracker returning Pong's first ball, over 16 runs of at most 5 seconds:

```json
{"command": "goals", "action": "evaluate", "goals": {"version": 1, "game": "pong", "seed": 7, "config": {"p1": "human", "p2": "bot", "win_score": 3}, "players": [{"slot": 0, "bot": "pong-tracker"}], "profiles": {"novice": "novice"}, "run": {"stops": [{"event": {"kind": "win"}}], "max_seconds": 5}, "metrics": {"return": {"time_to": {"event": {"kind": "paddle_hit", "id": 0}}}}, "goals": [{"name": "a novice returns the first ball", "profile": "novice", "metric": "return", "stat": {"rate": "reached"}, "target": {"at_least": 500}, "unit": "per_mille"}], "budget": {"runs_per_eval": 16}}}
```

```json
{"response": "goals", "report": "<root>/.linterna/goals/inline-pong-82a29f0d2db3f2c0/report.json", "goals": [{"name": "a novice returns the first ball", "profile": "novice", "metric": "return", "target": {"at_least": 500}, "unit": "per_mille", "weight": 1, "after": {"runs": 16, "censored": 10, "missing": 0, "estimate": {"at": 375}, "interval": [{"at": 184}, {"at": 614}], "status": "uncertain"}}], "stop": null, "kept": [{"path": "<root>/.linterna/goals/inline-pong-82a29f0d2db3f2c0/replays/novice-0.json", "tick": 300, "profile": "novice", "run": 0, "reasons": ["nearest the median of return", "stopped by the tick limit"]}, {"path": "<root>/.linterna/goals/inline-pong-82a29f0d2db3f2c0/replays/novice-1.json", "tick": 300, "profile": "novice", "run": 1, "reasons": ["stopped by the tick limit"]}, {"path": "<root>/.linterna/goals/inline-pong-82a29f0d2db3f2c0/replays/novice-2.json", "tick": 300, "profile": "novice", "run": 2, "reasons": ["stopped by the tick limit"]}], "warnings": []}
```

## branch

Rewind, change, branch: re-runs a replay beside a changed copy of it and reports where the two futures part. The replay is a file (`path`, inside the root) or an open `session`'s whole recording (the session is left as it is). The change is `sets`, config overrides as `open` takes them, present from tick 0, and/or `inputs` (as `step` takes them, without `navigate`) replacing the recorded inputs from tick `at` for `ticks` ticks. Both runs step to `until` (default the replay's end, at most 1,000,000 ticks). `first_divergence` is the first tick (a state tick, as `seek` takes) where the runs differ, or `null`; `diffs` holds the state differences at that tick and at each `diff_at` tick. Games keep their tuning in their state, so a config change always differs at tick 0 in hash mode; `watch`, `ignore` and `ignore_initial` compare chosen parts of the state instead, so the tweak is judged by its effects. `keep: true` keeps the branch as a new session at `until`, named in `session`. The options, the answer's fields and the limits are on [Branching a replay](../build/branching-a-replay.md), and `linterna game-branch` does the same from the command line. Here a faster ball first moves differently at tick 46, once the serve delay is over:

```json
{"command": "branch", "path": "left-up.json", "sets": ["/ball_speed=\"14\""], "ignore_initial": true, "until": 120}
```

```json
{"response": "branched", "game": "pong", "at": 0, "until": 120, "base_diverged": null, "first_divergence": {"tick": 46, "what": "state"}, "base_hash": "7641d119d2e21ea8", "branch_hash": "36a3dfea5fdbb543", "diffs": [{"tick": 0, "diff": {"changes": [{"pointer": "/params/ball_speed", "base": 786432, "branch": 917504}, {"pointer": "/speed", "base": 786432, "branch": 917504}], "count": 2, "truncated": false}}, {"tick": 46, "diff": {"changes": [{"pointer": "/ball/0", "base": 11701, "branch": 13651}, {"pointer": "/ball/1", "base": 5904, "branch": 6888}, {"pointer": "/ball_y_ring/0", "base": 5904, "branch": 6888}], "count": 3, "truncated": false}}], "session": null}
```

## tool

Lets the user tune a game by hand while they play it (see [Tune a running game](../build/tuning-a-running-game.md)). You write a tool: a title, the game and up to 32 controls, each naming one config value by JSON pointer. It opens as a panel in their window, they drag and see the game change, and their Done writes the config file. You then read what they changed. You never write that file, and no answer holds the config or the tool.

The game must run in a window: a desktop build that has `Play::tools(dir)` and `Play::config_file`, either a debug build or a release build with the `tuning-tools` feature. `dir` is that same folder, inside the root, and defaults to the root.

| `action` | Fields | What it does |
|---|---|---|
| `open` | `name`, `tool`, `window`, `dir` | Asks the window to open a new `tool`, or the one saved as `name` when `tool` is left out. The window saves a new tool once it has opened |
| `result` | `name`, `window`, `dir` | The tool's `status`, and in `edits` each value the user changed: as it was when the tool opened, and now |
| `close` | `name`, `window`, `dir` | Asks the window to close the tool. The user is asked first about edits they have not applied |
| `list` | `game`, `dir` | Names and titles of the saved tools, of every game or of one |
| `delete` | `name`, `dir` | Removes a saved tool |
| `prefs` | `prefs`, `dir` | Changes the panel's preferences given (`null` resets one) and answers with all of them. They hold for every tool |

A control is one of `slider`, `number`, `toggle` and `choice`, and that key holds the pointer. A number says with `as` how the config stores it: `int` (45), `fx_raw` (raw Q16.16, where 65536 is 1), `fx_text` ("12") or `float`. `min`, `max` and `step` are strings, in the units shown; `scale` multiplies what is stored to give what is shown. Look at the config (`schema` gives the default) before you choose. This one needs a window, so it is not part of the run above:

```json
{"command": "tool", "action": "open", "name": "ball", "tool": {"title": "Ball", "game": "pong", "blocks": [{"slider": "/ball_speed", "label": "Ball speed", "as": "fx_text", "min": "4", "max": "24", "step": "0.5"}]}}
```

```json
{"response": "tool", "name": "ball", "status": "requested", "window": "pong-9f3a61c2"}
```

Ask for the `result` once, after about a second, to see that it says `open` and not `refused`, whose `reason` says what to correct. Then tell the user and do not poll: tuning takes as long as they like. When they say they are done:

```json
{"command": "tool", "action": "result", "name": "ball"}
```

```json
{"response": "tool", "name": "ball", "status": "done", "edits": [{"path": "/ball_speed", "old": "12", "new": "12.5"}], "applied": true, "window": "pong-9f3a61c2"}
```

`status` is `requested` (the window has not answered, or the user is being asked about edits in the tool open before), `open`, `done`, `closed` (it closed another way, and `edits` are what the file got) or `refused`. `applied` is false while the file lacks some of the edits. The tool stays in the project as `tools/ball.tool.json`, so next time `open` needs only its name. With no window of the game the error is `no_window`, and a new tool is saved all the same. With several, `valid` names them: pass one as `window`.

## close

Ends a session and frees it. Its id is never reused.

```json
{"command": "close", "session": "s3"}
```

```json
{"response": "closed"}
```
