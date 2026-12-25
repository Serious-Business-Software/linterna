---
title: "Agent interface"
weight: 40
description: "Drive a game from the command line or an MCP client."
engine_version: "%%ENGINE_VERSION%%"
---

Drive a game from the command line or an MCP client.

- [The agent interface](overview.md): How an AI agent or a script drives a registered Linterna game headlessly: the three front ends (MCP server, REPL, Rust library), how to register the MCP server, the REPL protocol, sessions, hashes and inputs.
- [The commands](commands.md): Every agent command with its JSON request and answer: games, schema, open, step, state, hash, capture, inspect_3d, spatial_check, fork, seek, save, load, verify, query, repro, ui, goals, branch, tool and close, run in order on one fresh server.
- [MCP tools](mcp-tools.md): The tools the linterna MCP server offers and the parameters of each.
- [Command line reference](command-line.md): Every linterna command and its options, as the program prints them.
- [Errors](errors.md): What a failed agent command returns (a code, a message and the valid choices), and every error code with when it happens.
- [Long calls, files and one server](operations.md): How long agent calls report progress and cancel, where commands may read and write files (the root), how one server runs calls one at a time, how many sessions it keeps, and playing an online match without a window.
- [Motion helpers for game code](motion-helpers.md): Easing curves and tweens, the deterministic camera (follow, zoom, shake, bounds) and frame-by-frame clips that a game uses to move things without breaking replays.
