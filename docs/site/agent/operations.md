---
title: "Long calls, files and one server"
weight: 40
description: "How long agent calls report progress and cancel, where commands may read and write files (the root), how one server runs game commands one at a time, how many sessions it keeps, and playing an online match without a window."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers four things about running the agent interface for real: what happens to a long call that is cancelled, which files a command may touch, how a server treats many calls, and how an agent plays an online match without a window. The commands are on [The commands](commands.md).

## Long calls: progress and cancellation

`step`, `load`, `verify`, `query`, `branch` and `seek` report progress every 1,000 ticks and at the end, and check for a cancel before every tick. For `seek` the ticks counted are the ones it re-runs from the nearest snapshot. When `load` or `verify` finds a mismatch, its final progress report includes that step. `query` and `verify` count the replay's ticks, and a `query` with a `to` before the replay's end ends its progress at `to`; `branch` counts the ticks both runs advance together up to `until`. Over MCP, a call that carries a progress token gets `notifications/progress` with `progress` (ticks done) and `total`.

- A cancelled `step` keeps the session at its last whole tick. Its recorded inputs match its hashes, so `save` then `verify` still passes. The events of the ticks that ran are not in the error; they are in the session's replay (`save` writes them).
- A cancelled `seek` changes nothing: the session stays at the tick it was at. A cancelled `verify`, `query` or `branch` reports no result, only the cancel, and a cancelled `branch` with `keep` keeps no session. `repro` and `goals` do not report progress or check for a cancel.
- A cancelled `load` keeps its partial session open at the last verified state tick. The error message names its id (`...; the loaded session s4 is open there`).
- Over MCP, a cancelled call gets no result at all: the protocol forbids answering a cancelled request, so the client reports the call as cancelled, never as a result or a tool error. Send `hash` afterwards to see where the session stopped. A call cancelled while it was still waiting for another call to finish never runs.
- In the REPL and the library, a cancelled call is an error with the code `cancelled`.

## Files and the root

Every path in a command (`save`, `load`, `verify`, `query`, `branch`'s `path`, `repro`'s `path` and `tests`, `goals`' `path`, and the `dir` of `capture` and `tool`) resolves against the root, `--root`, which must exist and defaults to the current directory. A relative path is relative to the root, and an absolute path is accepted only when it is inside it. A path that resolves outside the root, after following `..` and symlinks, is refused with `path`, whose `valid` list names the root. Captures default to `<root>/.linterna/captures`, created owner-only. `save` writes only `.json` files, never overwrites a file that is not a game replay, and writes through a temporary file and a rename, so a failure never leaves half a file. The other commands that write do so only inside the root too: `repro` writes its test and bundle into its `tests` folder (default `tests`) and never overwrites a file (a taken name gets `_2`, `_3`, ...), and it checks the folder's `data` and `suite/main.rs` against the root as well, so a link that leaves it is refused; `goals` writes its report, kept replays and heat maps into `.linterna/goals/<name>-<digest>/` and refuses a folder that holds a different report. `tool` writes `tools/` in its `dir` and `.linterna/live/`. `query` and `branch` read replay files and write nothing (a kept branch is a session, not a file). The `linterna game-branch` command line takes its root from the current directory, and `linterna repl` and `linterna mcp` from `--root`.

A library engine from `Engine::new` has no root: it trusts its Rust caller's paths. `Engine::with_root` applies the rules above, and both front ends always use it.

## One server, many calls

All sessions on a server live in one engine, and calls that run game commands take turns. Each command runs to the end or until cancelled before the next starts, even on different sessions. A server keeps at most 16 sessions open at once (`open`, `fork`, `load` and a `branch` with `keep` each make one): the next is a `limit` error that says so, and a `close` makes room. Calls sent without waiting for the previous answer (pipelined) may run in either order, so wait for an answer before sending a call that depends on it. Separate servers share nothing.

When the MCP client disconnects, the server exits, and its sessions are gone; `save` anything worth keeping.

## Online play without a window

An agent can also play one member of an online match, with scripted inputs and no window, and compare the result with the other member. This is not an agent command: it is the `linterna online` command with `--headless`, and it prints JSON lines on standard output. `linterna netplay-server --port 0` starts a local relay and prints the address it listens on first. The host prints the room code once it waits, and every member prints the confirmed state hash once the tick given by `--ticks` is confirmed, then exits 0. Hand the code to the joiner and compare the two hashes: equal hashes mean both members simulated the same match.

```sh
linterna netplay-server --port 0
linterna online pong --relay ws://127.0.0.1:53817 --host --headless --ticks 600 --script 1
linterna online pong --relay ws://127.0.0.1:53817 --join K7MQ2X --headless --ticks 600 --script 2
```

```text
{"listening":"ws://127.0.0.1:53817"}
{"code":"K7MQ2X"}
{"hash":"3f0c9a1d5e7b2468","tick":600}
```

`--script` is the seed of the scripted inputs, `--ticks` defaults to 600, and `--seed` sets the match seed (the host's is used). A refusal (a malformed code, a room that does not exist, a relay that cannot be reached), a match that ends before the tick is confirmed, and a match that has not confirmed it within 120 seconds all exit non-zero with the reason on standard error. `--record PATH` writes the match's confirmed replay, which `linterna game-verify` or the `verify` command can re-run, and a desync writes `desync.json` beside it (or in the working directory). What the match is and how a game takes part are on [Online play](../build/online-play.md); running a relay for players is on [The netplay relay](../cloud/netplay-relay.md).
