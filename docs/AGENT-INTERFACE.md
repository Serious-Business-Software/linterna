# The agent interface

Linterna lets an agent drive any registered game the way a developer would: open it, play it, rewind it, look at it, branch it, save it and check it. There is one command set with three front ends, and all three run the same code (`agent::Engine`):

| Front end | How to reach it | What a command looks like |
|---|---|---|
| MCP server | `linterna mcp --root <dir>`, launched by an MCP client over stdio. The server includes command instructions in its `initialize` and `server/discover` answers | One tool per command, named after it. The arguments are the command's fields without `command`. |
| REPL | `linterna repl --root <dir>`: one JSON command per stdin line, one JSON answer per stdout line | The command as JSON, `{"command": "hash", "session": "s1"}`. The answer is the response with `"ok": true` added, or `{"ok": false, "error": {...}}`. `verify` keeps its own `ok`, so a replay that diverges answers `"ok": false` with no `error`. |
| Rust library | `agent::Engine::with_root(registry, root)`, then `engine.execute(cmd, &progress)` | An `agent::Command`; `agent::parse_command` turns the JSON form into one. |

To register the server with Claude Code at user scope, build `linterna` in release and run `claude mcp add --scope user linterna -- <absolute path>/target/release/linterna mcp`. The server's root is then the directory Claude Code starts it in.

MCP clients can read this guide from the `linterna://docs/agent-interface` resource. The `getting-started` prompt guides a user through choosing a game, reading its defaults and starting a session.

The examples use the built-in catalog, which includes Pong and Lantern. Each command below is a REPL line followed by its answer, shown as the library returns it (without the REPL's `"ok": true`). Over MCP, the same example is the tool named by `command`, with the remaining fields as its arguments, and the answer is the tool result's structured content. The examples run in order on one fresh server, and a test (`crates/app/tests/front_end_parity.rs`) runs them through all three front ends and checks that every answer is the same and matches what this page shows. The examples of `tool` that need a running game are run by `crates/app/tests/tool_front_ends.rs`, with a Pong window in the test. Paths in answers are absolute; this page writes the root as `<root>`.

## Sessions, ticks and hashes

A session is one running game. `open`, `fork` and `load` create one and return its id (`s1`, `s2`, ...); ids are never reused on a server. A session is at a whole tick at all times, and every input sent to it is recorded, so it can be saved as a replay and verified hash for hash later. The hash is a 16-digit hex digest of the whole game state at the current tick: two sessions with the same hash are in the same state.

Game state is integer only. Pong's positions and speeds are fixed point with 16 fractional bits, so `491520` is 7.5 units.

Inputs are given per player index as `{"players": [...]}`, with one to four players (an empty list is an error); the players not given are idle. Each player has `axis` (two values, each clamped to -1..=1; `[0, 0]` when omitted) and `buttons` (a bitset: 1 action, 2 start, 4 back, 8 secondary, 16 run, 32 interact, 64 sleep; 16384 and 32768 say that the app went to the background and came back; 0 when omitted). An optional `mouse` field may also be provided with `pos` (`{"chunk": [x, y], "local": [x, y]}`), `buttons` (1 left, 2 right, 4 middle), and `wheel` (signed integer delta); when omitted it is not written to replays. Replays always store all four players with both fields. An inputs object may also carry one UI action for a game that declares widgets, in `ui` (see `ui` below). It may carry one answer from a host service, such as the store, in `signal`: `{"kind": 1, "id": 0, "value": 1}`, as replays record it (the numbers are in `linterna::game::signal` and `linterna::game::purchases`); a session here has no services, so the answers are yours to give. For a game that reads a phone's sensors or several fingers it may carry `motion` (`{"down": [0, -64, 0], "turned": [0, 0, 0], "push": 0}`: the way down at 64 to one g, hundredths of a degree turned about each axis since the last tick, and the push at 16 to one g; any of the three may be left out), `fingers` (exactly five places, each `null` or `{"pos": [x, y]}` in screen space) and `face` (`{"gaze": [0, 0], "closed": [0, 0], "head": [0, 0, 0]}`: tenths of a millimetre from the camera, how closed the left and right eyes are from 0 to 100, and tenths of a degree). For a game with a crank it may carry `crank` (`{"angle": 0, "change": 0, "docked": false}`, in hundredths of a degree). An unknown field name is a `bad_inputs` error naming it. In Pong, player 0 is the left paddle and player 1 the right, `axis[1] = 1` moves a paddle up and `-1` down, and a paddle whose config says `bot` (`p1` or `p2`) ignores its input.

## The commands

### games

Lists the registered games.

```json
{"command": "games"}
```

```json
{"response": "games", "games": [{"name": "pong", "tick_rate": 60, "description": "Pong for two players; each paddle is a human or a bot", "bots": [{"name": "pong-tracker", "about": "follows the ball with its paddle (slot 0 is the left paddle, 1 the right; set that player to human)"}]}, {"name": "lantern", "tick_rate": 60, "description": "Lantern: find the exit of a dark maze by lantern light; running is fast but noisy, and wanderers follow noise (set /bot=true for a simple bot)", "bots": [{"name": "lantern-pathfinder", "about": "walks the shortest path to the exit and steps back from a visible wanderer (set /bot to false)"}]}]}
```

### schema

A game's config as a JSON Schema, and its default config. Use it before `open` to see which values `config` and `sets` may change.

```json
{"command": "schema", "game": "pong"}
```

```text
{"response": "schema", "schema": {"$schema": "https://json-schema.org/draft/2020-12/schema", "properties": {"ball_speed": {...}, ...}, ...},
 "default_config": {"ball_speed": "12", "ball_speed_max": "26", "ball_speed_step": "0.75", "bot_reaction_ticks": 8, "bot_speed": "9",
                    "p1": "human", "p2": "bot", "paddle_speed": "16", "serve_delay_ticks": 45, "win_score": 7}}
```

### open

Starts a session at tick 0 from a game, a seed, an optional whole `config` (the default when omitted) and `sets`, overrides applied in order, each `<json pointer>=<json value>` (for example `"/p1=\"bot\""`). A bad value is a `bad_config` error naming the override.

```json
{"command": "open", "game": "pong", "seed": 1}
```

```json
{"response": "opened", "session": "s1", "tick": 0, "hash": "cf84ae67a9c9bf2a"}
```

### step

Advances a session by `ticks` (at most 1,000,000 per call, and never past tick 10,000,000 in all, the furthest tick `seek` and `verify` reach; a step that would pass it is a `limit` error and changes nothing). `inputs` is one `Inputs` object held for every tick, or an array with exactly one per tick; omitted, every player is idle. The answer lists the events the game emitted during the step, in order. Pass `max_events` (a non-negative integer, or `null` for no cap) to keep at most that many events in the answer; the session still steps every tick and records every event in its replay, and when any events are left out of the answer `events_omitted` reports how many were omitted (left out when zero). When a UI action is dropped before its tick (the widget is unknown, disabled, out of the open dialog's scope or of the wrong kind, or the game declares no widgets), the answer also has `ui_rejected`, a list of `{"tick": 12, "reason": "disabled"}` with the tick the action was given for; it is left out when nothing was dropped. Here the left paddle is held up for 600 ticks (ten seconds):

```json
{"command": "step", "session": "s1", "ticks": 600, "inputs": {"players": [{"axis": [0, 1]}]}}
```

```json
{"response": "stepped", "tick": 600, "hash": "c77618a6943dd143", "events": [{"kind": "paddle_hit", "id": 1, "value": 835584}, {"kind": "score", "id": 1, "value": 1}, {"kind": "score", "id": 1, "value": 2}, {"kind": "score", "id": 1, "value": 3}]}
```

### state

Reads the state at the session's tick: the whole state when `pointer` is omitted or `""`, or the part a JSON pointer (RFC 6901) names. `"/"` is not the whole state: it names the key `""`. Here `paddle_y` holds the left and right paddles' heights:

```json
{"command": "state", "session": "s1", "pointer": "/paddle_y"}
```

```json
{"response": "state", "tick": 600, "value": [491520, -148000]}
```

### hash

The session's tick and hash, without changing anything.

```json
{"command": "hash", "session": "s1"}
```

```json
{"response": "tick", "tick": 600, "hash": "c77618a6943dd143"}
```

### capture

Renders the session's current frame to a PNG at `size` (width, height) and returns its path and a short text description of what was drawn (each draw item's id and bounds). The file is `<dir>/<session>-t<tick>.png`; `dir` defaults to `<root>/.linterna/captures`. The image bytes are not sent back: read the file. For 3D sessions, optional `camera_3d` (`"active"`, `{"bookmark": "<name>"}`, `{"look_at": {"eye": [x, y, z], "target": [x, y, z], "fov_deg": ...}}`, `{"orbit": {"target": [x, y, z], "yaw_deg": ..., "pitch_deg": ..., "distance": ...}}`, `{"frame_ids": [id, ...]}`, or `"sheet_4up"` for a 2x2 contact sheet of active, top ortho, side ortho, and three-quarter views) overrides the viewpoint, and optional `pass` (`"color"`, `"depth"`, `"normal"`, `"id"`, `"wireframe"`, `"clusters"`, `"detail_levels"`, `"colliders"`, `"navmesh"`) renders diagnostic AOV or spatial geometry views; omitting both (or passing `null`) preserves the default capture behavior.

The `games` command lists the games the connected server can open. Games can also take screenshots in their own tests or examples with `linterna::screenshot` (see the guide's "Screenshots without a window").

A game in its own repository serves these same commands over its own catalog: its `cargo xtask` builds an `app::Catalog` of its games and hands the engine's command line to `app::tool::main`, so `cargo xtask repl`, `cargo xtask mcp` (with `--previews` for games it marks as previews) and `cargo xtask game-capture <game>` open its games, and its `.mcp.json` points an agent there. The survival repository's map preview, for example, is `cargo xtask game-capture survival --tick 0 --out map.png --set /layout_overlay=true`.

```json
{"command": "capture", "session": "s1", "size": [640, 360]}
```

```text
{"response": "captured", "path": "<root>/.linterna/captures/s1-t600.png", "size": [640, 360],
 "description": "14 draw items; id 1: x 496.75..497.25, y 518.00..521.00; id 2: x 526.75..527.25, y 508.24..511.24; ..."}
```

### inspect_3d

Queries exact pixel picks (`draw_id`, `world_pos`, `depth`, `normal`) and per-target visibility (`bbox`, `projected_pixels`, `visible_pixels`, `visible_fraction`, and ranked `blockers`) on the current frame (`size` defaults to `[320, 180]`, optional `camera_3d` overrides the camera). When called on a pure-2D session with no 3D content, it returns `has_3d: false` with `hit: null` picks and an empty `visibility` list.

```json
{"command": "inspect_3d", "session": "s1", "pixels": [[160, 90]], "targets": [1]}
```

```json
{"response": "inspected_3d", "tick": 600, "has_3d": false, "size": [320, 180], "picks": [{"pixel": [160, 90], "hit": null}], "visibility": []}
```

### spatial_check

Evaluates automated 3D spatial rules (`"grounding"`, `"intersections"`, `"framing"`, `"reachability"`, `"reachability_with_size"`, `"reachability_with_profile"`; defaults to grounding and intersections when `checks` is empty or omitted). Like `verify`, `spatial_check` keeps its own `ok` field in REPL JSON answers so a failing check answers `{"ok": false, "response": "spatial_checked", ...}` with no `error`. Use `reachability_with_size` with `from_landmark`, `to_landmark`, `height` and `radius` to check the route for a custom character size. Use `reachability_with_profile` with the same parameters plus `max_step` in world units and `max_slope_degrees` for custom movement limits. When called on a pure-2D session with no 3D content, it returns `has_3d: false`, `ok: true`, and `findings: []`.

```json
{"command": "spatial_check", "session": "s1"}
```

```json
{"response": "spatial_checked", "tick": 600, "has_3d": false, "ok": true, "findings": []}
```

### fork

Copies a session, history included, into a new independent session at the same tick, so you can try two things from one moment.

```json
{"command": "fork", "session": "s1"}
```

```json
{"response": "opened", "session": "s2", "tick": 600, "hash": "c77618a6943dd143"}
```

### seek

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

### save

Writes a session's replay (game, config, seed, and every tick's input, hash and events) to `path`, which must end in `.json`. It overwrites only a file that is already a game replay. Saves are pretty-printed JSON by default (about 500 bytes per tick); pass `"compact": true` to write compact single-line JSON instead (omitted, `false`, or `null` writes pretty-printed JSON).

```json
{"command": "save", "session": "s1", "path": "left-up.json"}
```

```json
{"response": "saved", "path": "<root>/left-up.json", "ticks": 600}
```

### load

Opens a new session from a replay file, stepped through its recorded inputs to `tick` (the end of the replay when omitted). A replay of a launched session (version 2, with a `launch` field holding the date, capabilities, entry and profile it started with) opens with that context, so it runs as it was recorded; version 1 replays have no context. Replays that require content packs are refused. It steps at most 1,000,000 ticks, so a replay longer than that loads only with a `tick` of at most 1,000,000; without one it is a `limit` error. `load` checks the hash and events for each step through the requested state tick. A mismatch returns a `replay` error with the zero-based input index of the first mismatching step and opens no session. It requires equal input, hash and event counts, and parses only the hashes it needs. Use `verify` to check the whole replay without opening a session.

```json
{"command": "load", "path": "left-up.json", "tick": 300}
```

```json
{"response": "opened", "session": "s3", "tick": 300, "hash": "eda23cc42cf3c719"}
```

### verify

Re-runs a replay file from tick 0 and compares every tick's hash and events with the recorded ones. Like `load`, it starts from the replay's launch context when it has one. `ok` is `true` when all match; otherwise `tick` is the first tick that differs and `what` is `"hash"` or `"events"`. A replay of more than 10,000,000 ticks is a `limit` error. Every recorded hash is read before the re-run starts, so a malformed hash anywhere is a `replay` error, even after a tick that diverges. A replay that diverges is still a successful command: it is not an error, and in the REPL its answer's `ok` is `false` with no `error`.

```json
{"command": "verify", "path": "left-up.json"}
```

```json
{"response": "verified", "ok": true, "tick": null, "what": null}
```

### query

Asks questions of a recorded replay. It re-runs the replay from tick 0, checks every tick's hash and events against the recording, and answers each question with its matches and a one-line summary. A replay that does not match its recording answers nothing: it is a `replay` error naming the first state tick that differed (one past `verify`'s tick, which counts inputs). Ticks in answers are state ticks, the ones `load`, `seek` and `hash` use, so `load` at a reported tick opens that moment. `questions` lists 1 to 32 questions, each with an optional `name` (`q0`, `q1`, ... by default) and one kind:

- `{"changed": "/pointer"}` lists every tick whose value at the pointer differs from the tick before, with `before` and `after`. A missing value reads as `null`.
- `{"stuck": {"pointer": "/player/pos", "seconds": 5}}` (or `"ticks"`) lists the spans `{"from", "to", "ticks", "value"}` where the value stayed put for at least that long. `within` lets each integer in it drift that far from where the span started, and `while`, a condition such as `"/alive == true"`, must hold on every tick of a span. A pointer starting `/@input` reads the recorded inputs that led to the tick instead of the state, so `"while": "/@input/players/0/axis/0 == 1"` keeps only the ticks the player pushed right.
- `{"when": "/alive == true", "for_ticks": 30}` lists the spans `{"from", "to", "ticks"}` where the condition held for at least `for_ticks` ticks (default 1).
- `{"events": {"kind": "score", "id": 0, "value": 3}}` lists every event of that kind, and of that `id` and `value` when given, as `{"tick", "kind", "id", "value"}`.
- `{"values": {"pointers": ["/ball", ""], "at": [0, 300]}}` reads up to 16 pointers (`""` is the whole state) at up to 64 increasing ticks, as `{"tick", "values": {"<pointer>": value}}`, the same values `load` at that tick and then `state` give.
- `{"probes": {"kind": "wanderer.step", "id": 2}}` lists the decision details a game publishes with `TickCtx::probe`, as `{"tick", "kind", "id", "value"}`; leave `kind` out to see every kind the game probes. A probe's closure runs only while a query asks about it. A question keeps at most 1,024 probes per tick and counts the rest in its result's `dropped`.

`from` and `to` limit the ticks observed (the whole replay by default). A query that reads state observes at most 1,000,000 ticks. Each result has `count`, all the matches, and `matches`, the first of them: at most 10,000, and at most 1 MiB in total, shared equally by the questions. `truncated` says some were left out, and a value over 4,096 bytes is replaced by `"too large (<n> bytes)"`. The full rules are in `docs/superpowers/specs/2026-12-19-replay-queries-contract.md`. Here, every tick the score changed in the replay saved above:

```json
{"command": "query", "path": "left-up.json", "questions": [{"name": "score", "changed": "/scores"}]}
```

```json
{"response": "queried", "game": "pong", "ticks": 600, "tick_rate": 60, "from": 0, "to": 600, "results": [{"name": "score", "kind": "changed", "count": 3, "truncated": false, "matches": [{"tick": 308, "before": [0, 0], "after": [0, 1]}, {"tick": 435, "before": [0, 1], "after": [0, 2]}, {"tick": 566, "before": [0, 2], "after": [0, 3]}]}], "summary": "score: 3 changes, ticks 308..566"}
```

### repro

Turns a bug report into a regression test. `path` is an F9 report folder, its `bundle.json`, or a plain replay (such as one `save` wrote), which counts as a report at its last tick. It re-runs the report to its tick and checks every state's hash; when one differs, `reproduced` is `false`, `diverged_at` is that tick and nothing is written. Otherwise it writes `bug_<game>_t<tick>.rs` and `data/bug_<game>_t<tick>.json` into `tests` (default `tests`, inside the root), never overwriting a file. Without `expect` the test pins the report's hash and asks for the expected behavior; with `expect`, a replay query such as `"/alive == true"`, it asserts the query at the report tick, so it fails until the bug is fixed, and `fails_now` says whether it fails now. `message` says all of it in words, and `warnings` lists version differences between the report and this build. The test uses the `linterna` facade (`linterna::repro`), so `message` also warns when `tests` is not a package's `tests/` folder or its package does not depend on `linterna` (the example below runs in an empty root, so it warns). The test names the game by `std::any::type_name`, its defining path, so a game type defined in a private module and re-exported elsewhere, or defined in a binary, needs that line of the test edited.

```json
{"command": "repro", "path": "left-up.json", "tests": "crates/pong/tests"}
```

```json
{"response": "reproduced", "game": "pong", "tick": 600, "hash": "c77618a6943dd143", "reproduced": true, "diverged_at": null, "test": "<root>/crates/pong/tests/bug_pong_t600.rs", "data": "<root>/crates/pong/tests/data/bug_pong_t600.json", "fails_now": null, "message": "the pong bug report at tick 600 reproduces bit for bit (hash c77618a6943dd143); wrote bug_pong_t600.rs and data/bug_pong_t600.json\nwarning: the tests folder is not the tests/ folder of a package, so cargo will not build the test there\nedit its expected_behavior test to say what should have happened", "warnings": []}
```

### ui

Lists a session's widgets (the menus, panels, dialogs and inventories a game declares with `Game::ui`) as a headless host lays them out: the default theme, no string tables (a text key shows as `[missing: key]`) and the game's camera. `widgets` has one line per widget in tree order, indented by depth: its role, its id in hex, its rectangle on the 1280 by 720 virtual screen as `x,y wxh`, the text it shows, its value (`=on`, a slider's `=0.5 in 0..1`, a slot's `=sprite/frame xcount` or `=empty`), a tooltip, and the flags `focused`, `held` (a slot picked up), `disabled`, `selected` and `hidden` (scrolled out of view). `warnings` lists what laying it out found, such as a missing string key. An optional `env` lays it out for another player: `text_scale` (100, 125, 150 or 200), `contrast` (`normal` or `high`), `locale` (a tag such as `pt-BR`), `safe_area` (`[top, right, bottom, left]` insets in virtual pixels) and `last_input` (`keyboard_mouse`, `touch` or `controller`, which picks the prompts shown). Pong declares no widgets, so its list is empty (pass `--previews` to open `tactics`, a built-in preview game that declares menus, a unit panel, confirm dialogs and an inventory):

```json
{"command": "ui", "session": "s1"}
```

For a game with a column of three buttons (Load disabled) over a bag of four empty slots, the `widgets` text reads:

```text
screen #b09bf6da 512,247 256x226
  column 512,247 256x226
    button #09e7db86 512,247 96x54 "Play"
    button #ba4999a0 512,301 101x54 "Load" disabled
    button #233b3f3b 512,355 96x54 "Quit"
    grid 512,409 256x64
      slot #370f76a9 512,409 64x64 =empty
      slot #e6e33798 576,409 64x64 =empty
      slot #d767f4cb 640,409 64x64 =empty
      slot #873bb5ba 704,409 64x64 =empty
```

Drive the widgets through `step`. An inputs object's `ui` holds one action for that tick, in the recorded forms: `{"focus": id}`, `{"activate": id}`, `{"alternate": id}` (a right click or long press), `{"set": [id, value]}` (a toggle, slider or tabs), `{"move": [from, to]}` (a slot's item dropped on another slot), `{"text": [id, "chunk", last]}` (up to 23 bytes of committed text) and `"back"`. Wherever an id goes, the widget may be named by its key instead, `"menu.play"` or `"bag.slot#3"` (the key, then `#` and the index, 0 when left out); the name is turned into the id before stepping, so the replay records the id. `{"navigate": "down"}` (or `up`, `left`, `right`) moves the focus as an arrow key would from the current focus, resolved on the headless layout each tick and recorded as the `focus` action it gives (nothing when there is nowhere to go):

```text
{"command": "step", "session": "s1", "ticks": 1, "inputs": {"players": [{}], "ui": {"activate": "menu.play"}}}
{"command": "step", "session": "s1", "ticks": 2, "inputs": [{"players": [{}], "ui": {"navigate": "down"}}, {"players": [{}], "ui": {"activate": "menu.quit"}}]}
```

`capture` draws the widgets over the frame as they look once settled, with the default theme.

### goals

Design by goals: plays a game many times with one of its goal bots (`games` lists them) at the skill profiles a goals file names, and measures its goals (see `docs/goals-format.md`). `action` is `evaluate` (the file's base config, on `budget.runs_per_eval` runs per profile) or `tune` (searches the file's `params` toward its goals within `budget.max_runs`). Give the file as `path`, inside the root, or the document inline as `goals`. The report, its kept replays, heat maps and curves are written to `.linterna/goals/<name>-<digest>/` under the root, `<name>` being the file's name without `.goals.json` (the game's name after `inline-` for an inline document, as `inline-pong`) and `<digest>` the evaluation's, so the same call writes the same folder; a folder holding a different report is refused. The answer is the report's path, its goal table (each goal's result `after`, and `before` for a tune's base), why a tune stopped (`stop`, null for an evaluation), the kept replays (`load` one at its `tick` to open the moment it shows) and the report's warnings; it carries no timing. A call may spend at most 72,000,000 ticks and 20,000 runs, the held-out reserve of a tune included (rule 22a of the contract); `linterna goals` on the command line takes larger budgets. A novice tracker returning Pong's first ball, over 16 runs of at most 5 seconds:

```json
{"command": "goals", "action": "evaluate", "goals": {"version": 1, "game": "pong", "seed": 7, "config": {"p1": "human", "p2": "bot", "win_score": 3}, "players": [{"slot": 0, "bot": "pong-tracker"}], "profiles": {"novice": "novice"}, "run": {"stops": [{"event": {"kind": "win"}}], "max_seconds": 5}, "metrics": {"return": {"time_to": {"event": {"kind": "paddle_hit", "id": 0}}}}, "goals": [{"name": "a novice returns the first ball", "profile": "novice", "metric": "return", "stat": {"rate": "reached"}, "target": {"at_least": 500}, "unit": "per_mille"}], "budget": {"runs_per_eval": 16}}}
```

```json
{"response": "goals", "report": "<root>/.linterna/goals/inline-pong-82a29f0d2db3f2c0/report.json", "goals": [{"name": "a novice returns the first ball", "profile": "novice", "metric": "return", "target": {"at_least": 500}, "unit": "per_mille", "weight": 1, "after": {"runs": 16, "censored": 10, "missing": 0, "estimate": {"at": 375}, "interval": [{"at": 184}, {"at": 614}], "status": "uncertain"}}], "stop": null, "kept": [{"path": "<root>/.linterna/goals/inline-pong-82a29f0d2db3f2c0/replays/novice-0.json", "tick": 300, "profile": "novice", "run": 0, "reasons": ["nearest the median of return", "stopped by the tick limit"]}, {"path": "<root>/.linterna/goals/inline-pong-82a29f0d2db3f2c0/replays/novice-1.json", "tick": 300, "profile": "novice", "run": 1, "reasons": ["stopped by the tick limit"]}, {"path": "<root>/.linterna/goals/inline-pong-82a29f0d2db3f2c0/replays/novice-2.json", "tick": 300, "profile": "novice", "run": 2, "reasons": ["stopped by the tick limit"]}], "warnings": []}
```

### branch

Rewind, change, branch: re-runs a replay beside a changed copy of it and reports where the two futures part (the contract is `docs/superpowers/specs/2026-12-19-rewind-branch-contract.md`). The replay is a file (`path`, inside the root) or an open `session`'s whole recording (the session is left as it is). The change is `sets`, config overrides as `open` takes them, present from tick 0 because a config is read only when the game starts (a replay saved from a partial config takes overrides of every default field), and/or `inputs` (as `step` takes them, without `navigate`) replacing the recorded inputs from tick `at` for `ticks` ticks, after which the recorded inputs go on. Both runs step to `until` (default the replay's end, at most 1,000,000 ticks). `first_divergence` is the first tick (a state tick, as `seek` takes, so `verify`'s tick plus one) where the runs differ, `what` being `"hash"` or `"events"`, or `null`. Games keep their tuning in their state, so in this hash mode a config change always differs at tick 0; `watch` and `ignore` (up to 16 JSON pointers each) compare chosen parts of the state instead (`what` is `"state"`), and `ignore_initial` ignores everything that already differs at tick 0, so a tweak is judged by its effects. `diffs` holds the state diff at the divergence and at each `diff_at` tick (up to 16), as at most 64 `{"pointer", "base", "branch"}` changes with a side left out where the pointer is absent and a side over 1 KB elided; under `ignore_initial` tick 0 is always listed, showing what was ignored. `base_diverged` says where this build stops reproducing the recording, `ui_rejected` lists the replacement UI actions the branch dropped (omitted when none), and `keep: true` keeps the branch as a new session at `until`, named in `session`. Here a faster ball first moves differently at tick 46, once the serve delay is over:

```json
{"command": "branch", "path": "left-up.json", "sets": ["/ball_speed=\"14\""], "ignore_initial": true, "until": 120}
```

```json
{"response": "branched", "game": "pong", "at": 0, "until": 120, "base_diverged": null, "first_divergence": {"tick": 46, "what": "state"}, "base_hash": "7641d119d2e21ea8", "branch_hash": "36a3dfea5fdbb543", "diffs": [{"tick": 0, "diff": {"changes": [{"pointer": "/params/ball_speed", "base": 786432, "branch": 917504}, {"pointer": "/speed", "base": 786432, "branch": 917504}], "count": 2, "truncated": false}}, {"tick": 46, "diff": {"changes": [{"pointer": "/ball/0", "base": 11701, "branch": 13651}, {"pointer": "/ball/1", "base": 5904, "branch": 6888}, {"pointer": "/ball_y_ring/0", "base": 5904, "branch": 6888}], "count": 3, "truncated": false}}], "session": null}
```

### close

Ends a session and frees it. Its id is never reused.

```json
{"command": "close", "session": "s3"}
```

```json
{"response": "closed"}
```

### tool

Lets the user tune a game by hand. When they want to try values themselves ("let me tune the ball speed"), write a tool: a title, the game and up to 32 controls, each naming one config value by JSON pointer. It opens as a panel in their running game, they drag and see the game change, and their Done writes the config file. You then read what they changed. You never write that file, and no answer holds the config or the tool.

The game must run in a window: a desktop build that has `Play::tools(dir)` and `Play::config_file`, either a debug build or a release build with the `tuning-tools` feature. `dir` is that same folder, inside the root, and defaults to the root.

| `action` | Fields | What it does |
|---|---|---|
| `open` | `name`, `tool`, `window`, `dir` | Asks the window to open a new `tool`, or the one saved as `name` when `tool` is left out. The window saves a new tool once it has opened |
| `result` | `name`, `window`, `dir` | The tool's `status`, and in `edits` each value the user changed: as it was when the tool opened, and now |
| `close` | `name`, `window`, `dir` | Asks the window to close the tool. The user is asked first about edits they have not applied |
| `list` | `game`, `dir` | Names and titles of the saved tools, of every game or of one |
| `delete` | `name`, `dir` | Removes a saved tool |
| `prefs` | `prefs`, `dir` | Changes the panel's preferences given (`null` resets one) and answers with all of them. They hold for every tool |

A control is one of `slider`, `number`, `toggle` and `choice`, and that key holds the pointer. A number says with `as` how the config stores it: `int` (45), `fx_raw` (raw Q16.16, where 65536 is 1), `fx_text` ("12") or `float`. `min`, `max` and `step` are strings, in the units shown; `scale` multiplies what is stored to give what is shown. Look at the config (`schema` gives the default) before you choose. Over MCP the input schema has every field.

```json with a window
{"command": "tool", "action": "open", "name": "ball", "tool": {"title": "Ball", "game": "pong", "blocks": [{"slider": "/ball_speed", "label": "Ball speed", "as": "fx_text", "min": "4", "max": "24", "step": "0.5"}]}}
```

```json with a window
{"response": "tool", "name": "ball", "status": "requested", "window": "pong-9f3a61c2"}
```

`requested` means the window has not answered yet, which takes it a fraction of a second. Ask for the `result` once, after about a second, to see that the tool opened:

```json with a window
{"command": "tool", "action": "result", "name": "ball"}
```

```json with a window
{"response": "tool", "name": "ball", "status": "open", "applied": true, "window": "pong-9f3a61c2"}
```

Tell the user it is open, and do not poll: tuning takes as long as they like. Ask again when they say they are done:

```json with a window
{"command": "tool", "action": "result", "name": "ball"}
```

```json with a window
{"response": "tool", "name": "ball", "status": "done", "edits": [{"path": "/ball_speed", "old": "12", "new": "12.5"}], "applied": true, "window": "pong-9f3a61c2"}
```

| `status` | What it means |
|---|---|
| `requested` | The window has not answered. If it stays so, the user is being asked about unapplied edits in the tool open before |
| `open` | The panel is open. `edits` are the changes so far, and `applied` is false while the file lacks some of them |
| `done` | The user pressed Done, and the file has the edits |
| `closed` | It closed another way. `edits` are what the file got, if anything, or with the `reason` that the window is gone, what was last heard |
| `refused` | It did not open, and `reason` says why, such as a pointer the running config lacks. Correct the tool and `open` it again |

The tool stays in the project as `tools/ball.tool.json`, so the next time its name is enough, and the user can press F7 without you:

```json with a window
{"command": "tool", "action": "open", "name": "ball"}
```

```json with a window
{"command": "tool", "action": "close", "name": "ball"}
```

```json with a window
{"command": "tool", "action": "list", "game": "pong"}
```

```json with a window
{"response": "tool", "tools": [{"name": "ball", "title": "Ball"}]}
```

```json with a window
{"command": "tool", "action": "delete", "name": "ball"}
```

```json with a window
{"response": "tool", "name": "ball", "deleted": true}
```

With no window of the game, `open` answers with the error `no_window`, which says how to start one. A new tool is saved all the same, so the user can start the game and press F7. With several windows the error's `valid` names them: pass one as `window`.

`list` and `prefs` need no window:

```json
{"command": "tool", "action": "prefs", "prefs": {"side": "left", "width": 480}}
```

```json
{"response": "tool", "prefs": {"side": "left", "width": 480, "text_scale": 100, "number_style": "slider", "pause_on_open": false}}
```

## Debug a run

Headless tests and bots use the library, not the commands: `linterna::game::trace` records a run per tick (state hash, chosen JSON-pointer watches, events), `diff_runs` reports the first divergent tick and the differing paths, and `compare_runs` runs two sessions in lockstep and stops at the first difference with the full state diff. `session_with` starts a session from a config with `--set`-style patches (`/p=json`, `+/list/-=json`, `-/list/3`), so an A/B run needs no source edit. The recipe is in the guide's "Debug a run". The session API itself is `game::session::Session` (`crates/game/src/session.rs`; `linterna::prelude::Session` in a game).

To step, hash, `seek` and `fork` a game that lives in its own crate, use its catalog server: a game repository's `cargo xtask mcp` (see above) serves `open`, `step`, `state`, `hash`, `seek`, `fork`, `capture` and `verify` for every game it registers. Register it with an MCP client that has a working directory option, or wrap the launch so the working directory is the game repository. In pi, add to `~/.pi/agent/mcp.json`:

```text
{"mcpServers": {"linterna": {"command": "sh", "args": ["-c", "cd /path/to/game-repo && exec cargo xtask mcp"]}}}
```

A game opens there only if its repository's `catalog()` registers it with `Catalog::game::<G>`.

## Errors

A failed command returns an error with a `code`, a `message` that names the problem, and `valid`, the choices that would have worked (empty when none apply). The REPL answers `{"ok": false, "error": {...}}`; over MCP it is a tool result with `isError: true`, whose text is the code, then the message with the valid choices and whose structured content is the error object (each tool's output schema accepts either its response or this error object, so clients that check structured content against the schema accept both); the library returns `Err(AgentError)`.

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
| `bad_pointer` | The pointer misses. The message names the deepest prefix that exists; `valid` lists its keys for an object, or `"0..N"` for an array of N items (so `"0..2"` means indices 0 and 1) |
| `bad_config` | A config or override value the game refuses, named in the message |
| `bad_inputs` | Every malformed command (a malformed `query` question names its field, such as `questions[2].changed`): JSON that does not parse, a missing or unknown command name (`valid` lists the names), a missing or mistyped field, inputs of neither shape, or a per-tick list whose length is not `ticks` |
| `limit` | `step` over 1,000,000 ticks or past session tick 10,000,000, `seek` past tick 10,000,000, `verify` or `query` of more than 10,000,000 ticks, a `query` that reads state over more than 1,000,000 ticks, `load` past 1,000,000 ticks, more than 16 open sessions, a `goals` call over 20,000 runs or 72,000,000 ticks, or a `branch` over 1,000,000 ticks or with more than 16 `diff_at`, `watch` or `ignore` entries |
| `replay` | A replay file that does not parse (reported by path, line and column only), has another version (or version 2 without a launch context, or 1 with one), names a game that is not registered, or is shorter than the `load` tick; unequal input, hash and event counts; an invalid hash among the steps being verified; unavailable content packs; a `load` whose replay diverges (the message uses the same zero-based input index as `verify`); a `seek` past the session's recording; or a `query` whose replay differs from its recording |
| `capture` | The headless GPU could not render the frame |
| `io` | A file could not be read or written |
| `path` | A path outside the root, one that cannot be resolved, a `save` path not ending in `.json`, or a `save` over a file that is not a replay |
| `no_window` | `tool` found no running window of the game to ask. The message says how to start one, whether the tool was saved, and which folder was looked in |
| `cancelled` | The call was cancelled (see below) |

## Long calls: progress and cancellation

`step`, `load`, `verify`, `query`, `branch` and `seek` report progress every 1,000 ticks and at the end, and check for a cancel before every tick. For `seek` the ticks counted are the ones it re-runs from the nearest snapshot. When `load` or `verify` finds a mismatch, its final progress report includes that step. Over MCP, a call that carries a progress token gets `notifications/progress` with `progress` (ticks done) and `total`.

- A cancelled `step` keeps the session at its last whole tick. Its recorded inputs match its hashes, so `save` then `verify` still passes. The events of the ticks that ran are not in the error; they are in the session's replay (`save` writes them).
- A cancelled `seek` changes nothing: the session stays at the tick it was at. A cancelled `verify` reports no result, only the cancel.
- A cancelled `load` keeps its partial session open at the last verified state tick. The error message names its id (`...; the loaded session s4 is open there`).
- Over MCP, a cancelled call gets no result at all: the protocol forbids answering a cancelled request, so the client reports the call as cancelled, never as a result or a tool error. Send `hash` afterwards to see where the session stopped. A call cancelled while it was still waiting for another call to finish never runs.
- In the REPL and the library, a cancelled call is an error with the code `cancelled`.

## Files and the root

Every path in a command (`save`, `load`, `verify`, `query`, `branch`, `repro`, `goals`, and the `dir` of `capture` and `tool`) resolves against the root, `--root`, which defaults to the current directory. A path that resolves outside the root, after following `..` and symlinks, is refused with `path`. Captures default to `<root>/.linterna/captures`, created owner-only. `save` writes only `.json` files, never overwrites a file that is not a game replay, and writes through a temporary file and a rename, so a failure never leaves half a file.

A library engine from `Engine::new` has no root: it trusts its Rust caller's paths. `Engine::with_root` applies the rules above, and both front ends always use it.

## One server, many calls

All sessions on a server live in one engine, and tool calls that run game commands take turns. Each command runs to the end or until cancelled before the next starts, even on different sessions. Calls sent without waiting for the previous answer (pipelined) may run in either order, so wait for an answer before sending a call that depends on it. Separate servers share nothing.

When the MCP client disconnects, the server exits, and its sessions are gone; `save` anything worth keeping.

## Online play without a window

`linterna online <game> --relay URL (--host | --join CODE) --headless --ticks N --script SEED` plays one member of an online match with scripted inputs and prints JSON lines on stdout: the host prints the code once it waits, and every member prints the confirmed hash once tick `N` is confirmed, then exits 0. An agent hands the code to the joiner and compares the two hashes; equal hashes mean both members simulated the same match. `linterna netplay-server --port 0` starts a local relay and prints the address it listens on first.

```text
{"listening":"ws://127.0.0.1:53817"}
{"code":"K7MQ2X"}
{"hash":"3f0c9a1d5e7b2468","tick":600}
```

A refusal (a malformed code, a room that does not exist, a relay that cannot be reached) exits non-zero with the reason on stderr. `--record PATH` writes the match's replay (for `game-verify`), and a desync writes `desync.json` beside it (or in the working directory).

## Motion helpers for game code

- `fixed::ease(Ease, t)` shapes an `Fx` progress value in `0..=1`. The
  quadratic and cubic families support ease-in, ease-out and both together.
  `Ease::OutBack` can overshoot. Use `Tween::value_at(tick)` to sample a
  transition between two fixed-point values and `Tween::done(tick)` to check
  completion. A zero-duration tween jumps on its start tick.
- `game::Camera` produces a `View`. Call `follow(target)` to update the
  tracked position, `tick(tick)` once per simulation tick, and `view()`
  when drawing. Use `set_follow` for the deadzone and rate, `set_zoom`
  for an eased half-height transition, and `set_shake` with a replayable
  seed before adding trauma. For bounded views, pass opposite world corners
  to `set_bounds` and the render dimensions to `set_viewport` (16:9 by
  default). Camera state can be cloned with game state and omitted from its
  JSON with `#[serde(skip)]` when it is used only for drawing.
- `game::Clip::new(frames, ticks_per_frame, playback)` builds an animation
  from a nonempty list of `SpriteId` values and a positive frame duration.
  Use `frame_at(elapsed_ticks)` to choose a sprite, and compare consecutive
  ticks with `frame_index_changed` to trigger events on zero-based indices.
  `Playback::Once` holds the last frame and reports completion after its
  full duration. `Loop` wraps and `PingPong` reverses without repeating either end.
- In `assets.json`, an optional `clips` object maps clip names to
  `frames` (an ordered list of image names), `ticks_per_frame`, and
  `playback` (`loop`, `once`, or `ping_pong`). A clip named `walk`
  gets a `sprites::clip_walk()` constructor when you run `cargo xtask assets <game>`.
  Each frame selects a named image. To play a strip inside a single image,
  use the atlas frame index on the sprite draw item.
