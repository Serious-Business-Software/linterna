---
title: "The agent interface"
weight: 10
description: "How an AI agent or a script drives a registered Linterna game headlessly: the three front ends (MCP server, REPL, Rust library), how to register the MCP server, the REPL protocol, sessions, hashes and inputs."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers the agent interface in %%ENGINE_VERSION%%: the three ways to reach it, how to register the MCP server with an MCP client, the line protocol of the REPL, and what a session, a hash and an input are. The commands themselves are on [The commands](commands.md), the failure codes on [Errors](errors.md), and every flag and tool parameter in the generated [Command line reference](command-line.md) and [MCP tools](mcp-tools.md).

Linterna lets an agent drive a registered game the way a developer would: open it, play it, rewind it, look at it, branch it, save it and check it. There is one command set with three front ends, and all three run the same code (`agent::Engine`):

| Front end | How to reach it | What a command looks like |
|---|---|---|
| MCP server | `linterna mcp --root <dir>`, launched by an MCP client over stdio. The server includes command instructions in its `initialize` and `server/discover` answers | One tool per command, named after it. The arguments are the command's fields without `command`. |
| REPL | `linterna repl --root <dir>`: one JSON command per stdin line, one JSON answer per stdout line | The command as JSON, `{"command": "hash", "session": "s1"}`. The answer is the response with `"ok": true` added, or `{"ok": false, "error": {...}}`. `verify` keeps its own `ok`, so a replay that diverges answers `"ok": false` with no `error`. |
| Rust library | `agent::Engine::with_root(registry, root)`, then `engine.execute(cmd, &progress)` | An `agent::Command`; `agent::parse_command` turns the JSON form into one. |

There are 21 commands. A session's own: `open`, `step`, `seek`, `state`, `capture`, `hash`, `fork`, `save`, `close`, `ui`, and for 3D games `inspect_3d` and `spatial_check`. Starting points: `games` and `schema`. Work on saved runs and reports: `load`, `verify`, `query` (questions about a replay), `repro` (a bug report to a regression test) and `branch` (rewind, change and compare a replay). `goals` is design by goals with a game's bots, and `tool` opens a tuning panel in a running game.

## Build the program

The engine is built from a checkout (see [Get Linterna](../start/install.md)). The program is the `linterna` binary of the `app` package. From the repository root:

```sh
cargo build --release -p app --bin linterna
```

The result is `target/release/linterna` (under the folder in `CARGO_TARGET_DIR` when that is set). A plain `cargo build -p app --bin linterna` works the same and gives `target/debug/linterna`, with less disk use and slower play. In the rest of this section `<linterna>` means the absolute path of that file. Nothing here needs a window: `repl` and `mcp` run headlessly. The window commands `play` and `run` are not part of the agent interface.

## Register the MCP server

A client launches the server as a subprocess and exchanges MCP messages over standard input and output. The server exits when the client disconnects.

In clients that show MCP resources, open **The Linterna agent interface** (`linterna://docs/agent-interface`) for the guide bundled with the server. In clients that show prompts, choose **Getting started** (`getting-started`) for a walkthrough of finding a game, reading its configuration and opening a headless session. The prompt takes no arguments.

For Claude Code, at user scope:

```sh
claude mcp add --scope user linterna -- <linterna> mcp --root <project directory>
```

For another MCP client, give it the same command in that client's configuration. In the common JSON form:

```json
{"mcpServers": {"linterna": {"command": "<linterna>", "args": ["mcp", "--root", "<project directory>"]}}}
```

`--root` sets the directory for command files. Replays and captures go there, and every path in a command is resolved against it (see [Files and the root](operations.md#files-and-the-root)). It must exist, and it defaults to the directory the client starts the server in, so pass it explicitly. `--previews` also lists the in-development games.

The games the program knows are the ones compiled into it. The `linterna` binary built as above has `pong` and `lantern`, and with `--previews` also `particles`, `particles_3d`, `physics-fixture`, `dig`, `dodge`, `platformer`, `skel_demo`, `tactics`, `tactics_25d` and `arena_3d`. The `games` answer also lists each game's goal bots (`pong-tracker` for Pong, `lantern-pathfinder` for Lantern). A game of your own is not in that list; see [Known gaps](../reference/known-gaps.md).

## The REPL protocol

`linterna repl --root <dir>` reads standard input one line at a time and writes one line of JSON to standard output for each command, flushing after each, until the input ends. It is the easiest front end for a script or a quick check.

- One line is one command, a JSON object with a `command` field. Blank lines are skipped and get no answer.
- Every other line gets exactly one answer line, in order. A failed command, a line that is not JSON, and a line that is not valid UTF-8 are answered with an error and the loop goes on.
- A success is the response object with `"ok": true` added. A failure is `{"ok": false, "error": {"code": ..., "message": ..., "valid": [...]}}` (see [Errors](errors.md)). A `verify` of a replay that diverges is a success with its own `"ok": false` and no `error`.
- All sessions live in one engine for as long as the process runs. When the input ends, the process exits and the sessions are gone, so `save` anything worth keeping.
- If `--root` does not exist the program prints an error and exits with a failure status before reading anything.

A short session (the answers are printed with their keys in alphabetical order):

```text
{"command": "open", "game": "pong", "seed": 1}
  -> {"hash":"cf84ae67a9c9bf2a","ok":true,"response":"opened","session":"s1","tick":0}
{"command": "step", "session": "s1", "ticks": 5}
  -> {"events":[],"hash":"1d40632126b8f90c","ok":true,"response":"stepped","tick":5}
{"command": "state", "session": "s7"}
  -> {"error":{"code":"unknown_session","message":"unknown session \"s7\"","valid":["s1"]},"ok":false}
```

Over MCP the same commands are tools: the tool name is the command, the arguments are the other fields, and the answer is the tool result's structured content (with a one-line text summary beside it). A failure is a tool result with `isError: true`.

The examples on [The commands](commands.md) are a REPL line followed by its answer, shown as the library returns it (without the REPL's `"ok": true`). They run in order on one fresh server and agree with what the program answers when run that way. Paths in answers are absolute; the pages write the root as `<root>`.

## Sessions, ticks and hashes

A session is one running game. `open`, `fork` and `load` create one (and so does a `branch` with `keep`) and return its id (`s1`, `s2`, ...); ids are never reused on a server. One server keeps at most 16 sessions open at once; past that these commands are a `limit` error until a `close` makes room. A session is at a whole tick at all times, and every input sent to it is recorded, so it can be saved as a replay and verified hash for hash later (see [Watching and replaying a run](../concepts/replays.md) and [Determinism](../concepts/determinism.md)). The hash is a 16-digit hex digest of the whole game state at the current tick: two sessions with the same hash are in the same state.

Game state is integer only. Pong's positions and speeds are fixed point with 16 fractional bits, so `491520` is 7.5 units.

## Inputs

Inputs are given per player index as `{"players": [...]}`, with one to four players (an empty list is an error); the players not given are idle. Each player has:

- `axis`: two values, each clamped to -1..=1; `[0, 0]` when omitted.
- `buttons`: a bitset, 0 when omitted. 1 action, 2 start, 4 back, 8 secondary, 16 run, 32 interact, 64 sleep. Bits 16384 and 32768 are the app-lifecycle flags the window sets on player one when the app is backgrounded or resumed; an agent normally leaves them alone.

An inputs object can also carry these optional fields, all left out of a replay when not given:

- `mouse`: `pos` (a world position as `{"chunk": [x, y], "local": [x, y]}`, where `local` is raw fixed-point), `buttons` (1 left, 2 right, 4 middle) and `wheel` (a signed integer delta).
- `aim`: an array of four slots, one per player, each `null` or `[x, y]` in -32767..=32767 with positive right and up, as a stick would give it. `[0, 0]` is recorded as `null`.
- `motion`: how a phone is held and moved, for a game that reads it: `down` (three numbers, 64 to one g, `[0, -64, 0]` when upright), `turned` (hundredths of a degree about each axis since the last tick) and `push` (0 to 255, 16 to one g). Any of the three may be left out. See [Tilt, shake and haptics](../build/motion-and-haptics.md).
- `fingers`: an array of exactly five places, each `null` or `{"pos": [x, y]}` in screen space, for a game that takes several fingers. A finger keeps its place until it lifts.
- `face`: the player's eyes and head, for a game that reads them: `gaze` (two numbers, tenths of a millimetre from the camera), `closed` (left and right, 0 to 100) and `head` (three numbers, tenths of a degree). Any of the three may be left out. See [Eyes and face](../build/face-and-eyes.md).
- `crank`: a handheld's crank, for a game that reads one: `angle` and `change` (hundredths of a degree) and `docked`. See [Black and white handhelds](../platforms/one-bit-handhelds.md#the-crank).
- `signal`: one answer from a host service such as the store, `{"kind": 1, "id": 0, "value": 1}`. A session has no services, so the answers are yours to give.
- `ui`: one action for a game that declares widgets (see `ui` on [The commands](commands.md#ui)).

An unknown field name is a `bad_inputs` error naming it. Replays always store all four players, each with both `axis` and `buttons`.

In Pong, player 0 is the left paddle and player 1 the right, `axis[1] = 1` moves a paddle up and `-1` down, and a paddle whose config says `bot` (`p1` or `p2`) ignores its input.

## The same work from the command line

Some of this work has a plain command-line form that needs no session: `linterna game-run` (run a game and print its hash, optionally recording a replay), `linterna game-state` (print the state at a tick), `linterna game-capture` (write one PNG), `linterna game-verify` (like `verify`), `linterna game-branch` (like `branch`, printing its answer as JSON; see [Branching a replay](../build/branching-a-replay.md)) and `linterna goals` (like `goals`, with bigger budgets). `linterna online --headless` plays one member of an online match without a window and is the way an agent checks that two members stay in step (see [Long calls, files and one server](operations.md#online-play-without-a-window)). Every flag is in the [Command line reference](command-line.md).

For headless tests and bots, use the library and not these commands: see [Debug a run](../build/debug-a-run.md).
