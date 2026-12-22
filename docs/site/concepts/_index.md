---
title: "Concepts"
weight: 20
description: "How determinism, seeds and replays work."
engine_version: "%%ENGINE_VERSION%%"
---

How determinism, seeds and replays work.

- [Determinism and random numbers](determinism.md): The three rules that keep a game's runs and replays identical (fixed-point numbers, seeded randomness, no clocks or hash maps), which of them the engine enforces, and how to draw random numbers inside and outside a tick.
- [Watching and replaying a run](replays.md): What a replay file holds, how to record one (game-run, the F9 bug report, Session::record), how to watch it in a window with linterna play --replay, and how to verify it with linterna game-verify.
