# Agent interface (Plan 4): design

Status: draft for owner review, 2026-11-30.

## Intent

Linterna is AI-first. That means an agent can drive any game the way a developer would: open it, play it, rewind it, look at it, change it and check it. Today an agent can do part of that through one-shot CLI commands (`game-run`, `game-state`, `game-capture`, `game-verify`), but each command starts from tick 0, and there is no MCP server. This plan gives agents one command set, reachable three ways: as a Rust library, as a CLI, and as an MCP server. All three run the same code.

It comes before the survival game so that the game's bots and agent playtesters can use it from day one, and so that watch mode, which comes next, can follow a session.

## Goals

1. **One command layer** (a new crate, `agent`) that owns open sessions and runs typed commands against any registered `Game`. The CLI and MCP server are thin front ends over it.
2. **Stateful sessions.** Open a game once, then step, seek, inspect, capture and branch without replaying from tick 0 each time.
3. **Everything is replayable.** Every input an agent sends is recorded, so any session can be saved as a replay and verified later, hash for hash.
4. **Answers built for agents.** Every result is JSON with a stable schema. State can be read by JSON pointer, so an agent asks for `/ball/pos` rather than dumping everything. Images come back as PNG files, with paths, plus a short text description of what is drawn.
5. **Errors that say how to fix them.** A wrong pointer, a bad config value or an unknown game names the field and the valid choices.

## Non-goals

- Watch mode itself. This plan only exposes the session events it will consume.
- Remote or networked access. MCP over stdio only for now, on the local machine; the SDK's HTTP transport can be added later for watch mode.
- Editing game code or assets through the interface. Agents edit files with their own tools; this interface runs and inspects games.
- Authentication or multi-user access.

## Commands

The full list, the same in all three front ends (the CLI spells them as subcommands, MCP as tools):

| Command | What it does |
|---|---|
| `games` | Lists registered games, with their tick rate and a one-line description |
| `schema` | Returns a game's config JSON Schema and its default config |
| `open` | Starts a session from a game, seed and config (file, overrides, or both). Returns a session id and the tick-0 hash |
| `step` | Advances N ticks with the given inputs (held for the N ticks, or a per-tick list). Returns the new tick, the hash and the events emitted |
| `seek` | Jumps to any tick, before or after the current one (re-simulating from the nearest snapshot) |
| `state` | Reads the state, whole or at a JSON pointer |
| `capture` | Renders the current tick to a PNG, at a chosen size, and returns its path and a short description |
| `hash` | Returns the current tick and hash |
| `fork` | Copies a session at its current tick into a new session, so an agent can try two things from the same moment |
| `save` | Writes the session's replay (config, seed and every input) to a file |
| `load` | Opens a session from a replay file, at its last tick or a chosen one |
| `verify` | Re-runs a replay and reports the first tick where any hash differs, if any |
| `close` | Ends a session |

Sessions live in memory in one process. The CLI's existing one-shot commands keep working, rewritten over this layer. A new `linterna repl` runs the commands interactively, as JSON lines on stdin and stdout, which is also how tests drive it.

## Approaches considered

| Approach | Trade-off | Outcome |
|---|---|---|
| A. One command layer, with the MCP server built on the official Rust MCP SDK (`rmcp`, maintained by the MCP project, actively released) | Adds `rmcp` and an async runtime (`tokio`) to the app side only. The simulation stays synchronous and deterministic, and the web build does not include them. In return we get correct protocol handling, protocol-version negotiation, progress notifications for long `step` and `seek` calls, cancellation, structured tool output, and tool schemas from the same `schemars` types the engine already uses. The streamable HTTP transport is also available later, for a remote or browser watch viewer | **Chosen** (owner asked for the best product over the easiest) |
| B. The same layer, with a small MCP server written in-house on serde_json | No new dependencies, but we would own protocol correctness and every spec revision, and would likely skip progress, cancellation and structured output at first. Subtle protocol bugs would make agents fail in ways that are hard to diagnose | Rejected |
| C. CLI only, with JSON output, and agents call it through their shell | Smallest, but no stateful sessions, so every question replays from tick 0, and agents can't hold a game open between calls | Rejected |

New dependencies, for owner approval: `rmcp` and `tokio` (and their transitive crates), added to the gate's approved list and used only by the `agent` crate and the app binary. They must pass `cargo deny`, and the gate's float and unsafe rules still apply to our code.

## Decisions (Claude's calls; engine plumbing)

- The `agent` crate depends on `game`, `render` and the game registry; the app's `registry.rs` stays the one place that names games.
- Session ids are short strings (`s1`, `s2`); a session's replay is the source of truth, and snapshots are a cache.
- Inputs in commands use the existing `PlayerInput` shape (`axis`, `buttons`), keyed by player index. New input kinds (the survival game's mouse aim) join here when the Game API gains them.
- Captures are written to a directory the caller names, defaulting to a temp folder per session. The MCP tool returns the path; it does not embed image bytes by default.
- `step` refuses more than 1,000,000 ticks in one call, and `seek` refuses ticks beyond 10,000,000, so an agent's mistake can't hang the process; both limits are constants.
- The MCP server logs to stderr only, so stdout carries nothing but protocol messages.
- Long `step`, `seek` and `verify` calls send MCP progress notifications and honour cancellation, checked between ticks, so a cancelled call leaves the session at a whole tick.
- Tool results use MCP structured output, with an output schema, plus a short text summary for clients that only read text.
- Every command and result type derives `JsonSchema`, and the MCP tool schemas are generated from those types, so the CLI, the library and MCP can't drift apart.

## Acceptance

- An agent connected over MCP can, without reading any docs beyond the tool descriptions:
  - open Pong;
  - play 600 ticks with the left paddle held up;
  - read the ball position;
  - capture a frame;
  - fork the session and try the paddle held down instead;
  - save both replays, and verify both.

  This is scripted as a test that speaks MCP over stdio to the real binary.
- Every command gives the same result through the library, the CLI and MCP (one test per command checks all three).
- The Pong hashes from the existing commands are unchanged.
- A bad pointer, config value, game name or session id returns an error that names the problem and the valid choices.
- Registered in Claude Code's MCP config on this machine, so the agents building the survival game can use it.

## Left to the builder

- The exact JSON field names, within the shapes above.
- The text descriptions returned with captures.
- How snapshots are spaced for `seek`. The existing `Session` caps snapshots at 64.
