---
title: "Asking questions of a replay"
weight: 390
description: "The agent query command: ask a saved replay where a value stayed put, every tick it changed, when a condition held, which events fired, values at chosen ticks and the probes a game publishes, with every field, answer and limit."
engine_version: "%%ENGINE_VERSION%%"
---

A saved replay can answer questions without anyone watching it: where the player was stuck, every tick the score changed, why an enemy turned left at tick 1200. The `query` command of `linterna repl` and `linterna mcp` (and `agent::Command::Query` in Rust) re-runs the replay from tick 0, checks every tick's hash and events against the recording, and answers each question with ticks and values plus a one-line summary per question. A query never changes the simulation, and a replay that no longer matches its recording answers nothing. To change a replay and compare the two futures instead, see [Branching a replay](branching-a-replay.md).

```json
{"command": "query", "path": "run.json", "questions": [{"name": "stuck", "stuck": {"pointer": "/player/pos", "seconds": 5}}, {"name": "score", "changed": "/scores"}]}
```

The request has `path` (a replay file inside the server's root, as `save` writes it or a goals run keeps it), `questions` (1 to 32), and optional `from` and `to`, the first and last state tick to observe (the whole replay by default). Ticks in answers are state ticks, the ones `load`, `seek` and `hash` use (tick N is the state after N steps), so `load` at a match's tick opens that moment.

## The questions

A question has an optional `name` (1 to 64 characters, unique in the call; `q0`, `q1`, ... by default) and exactly one of these kinds. Pointers are JSON pointers into the game's state as `state` takes them; `""`, the whole state, is accepted only in `values`. A value that is missing reads as `null` in `changed`, and does not hold in a condition.

| Kind | Asks | Each match |
|---|---|---|
| `{"changed": "/scores"}` | Every tick whose value at the pointer differs from the tick before. | `{"tick", "before", "after"}` |
| `{"stuck": {"pointer": "/player/pos", "seconds": 5}}` | The spans where the value stayed put for at least that long. | `{"from", "to", "ticks", "value"}` |
| `{"when": "/alive == true", "for_ticks": 30}` | The spans where the condition held for at least `for_ticks` ticks (default 1). | `{"from", "to", "ticks"}` |
| `{"events": {"kind": "score", "id": 0, "value": 3}}` | Every event of that kind, and of that `id` and `value` when given. | `{"tick", "kind", "id", "value"}` |
| `{"values": {"pointers": ["/ball", ""], "at": [0, 300]}}` | The values at up to 16 pointers on up to 64 increasing ticks. | `{"tick", "values": {"<pointer>": value}}` |
| `{"probes": {"kind": "wanderer.step", "id": 2}}` | The decision details a game publishes (below). | `{"tick", "kind", "id", "value"}` |

How each one reads:

- **`changed`** lists the tick where a value is first different, with the value before and after it. The `before` of the first observed tick is the value one tick earlier.
- **`stuck`** takes `pointer` and exactly one of `seconds` (1 to 3600, turned into ticks with the game's tick rate) or `ticks` (1 to 10,000,000). A span's `from` and `to` are the first and last state tick of it, `ticks` is `to - from + 1`, and `value` is the value the span started with. A span is reported when `to - from` is at least the least time. `within` (default 0, meaning equal) lets each integer in the value drift that far from where the span started. `while` is a condition that must hold on every tick of a span, so `"while": "/alive == true"` leaves out the ticks the player was dead.
- **`when`** takes a condition, `<pointer> <operator> <JSON value>` such as `/scores/0 >= 3` or `/alive == true`. The operators are `==`, `!=`, `<`, `<=`, `>` and `>=`; the ordered ones take integers on both sides, and a state value that is not an integer is an error (naming the question and the tick). `for_ticks` is 1 to 10,000,000 and goes only with `when`.
- **`events`** matches what the game emitted with `ctx.emit`. `kind` may not be empty.
- **`values`** is the same data `load` at that tick and then `state` give, for several ticks in one call. Every tick has to lie inside `from` to `to`.

### Reading the recorded inputs

A pointer that starts with `/@input` reads the inputs that led to the tick instead of the state. The recorded inputs have the shape `Inputs` has everywhere: `/@input/players/0/axis/0`, `/@input/players/0/buttons`. This is how to ask about what the player did, not only what happened:

```json
{"command": "query", "path": "run.json", "questions": [{"name": "pushed right", "stuck": {"pointer": "/player/pos", "seconds": 2, "while": "/@input/players/0/axis/0 == 1"}}]}
```

That finds where the player held right for two seconds and did not move: the ticks that are not held right are left out of every span. There is no input at tick 0, so an `/@input` pointer has no value there.

## The answer

```json
{"response": "queried", "game": "pong", "ticks": 600, "tick_rate": 60, "from": 0, "to": 600, "results": [{"name": "score", "kind": "changed", "count": 3, "truncated": false, "matches": [{"tick": 308, "before": [0, 0], "after": [0, 1]}, {"tick": 435, "before": [0, 1], "after": [0, 2]}, {"tick": 566, "before": [0, 2], "after": [0, 3]}]}], "summary": "score: 3 changes, ticks 308..566"}
```

`game`, `ticks` (the replay's length), `tick_rate`, the observed `from` and `to`, one entry in `results` per question in order, and a `summary` with one line per question, joined by newlines. A result has its `name` and `kind`, `count` (all the matches), `matches` (the first of them) and `truncated`. A `probes` result also has `dropped`. The summary line reads `<name>: <n> changes, ticks <first>..<last>` (the noun follows the kind: change, span, event, tick or probe), and for `stuck` and `when` it names the longest span: `<name>: 2 spans, longest 330 ticks (5.5 s) at 120..449`.

## Limits

| Limit | Value |
|---|---|
| Questions in one call | 1 to 32 |
| Ticks of a replay | at most 10,000,000 (a `limit` error past it, as for `verify`) |
| Ticks observed by a query that reads state | at most 1,000,000 between `from` and `to` (`limit`) |
| Matches a result lists | at most 10,000 |
| Bytes of all lists together | at most 1 MiB, shared equally by the questions |
| One value in a match | at most 4,096 bytes; a larger one is replaced by `"too large (<n> bytes)"` |
| `values` | 1 to 16 pointers on 1 to 64 ticks |
| Probes a question keeps per tick | 1,024 |

`count` always counts every match, and `truncated` says some were left out of `matches`, because of the count, the bytes or both. A query that reads only events, probes or `/@input` is not held to the 1,000,000-tick limit. A `to` past the replay's end, a `from` after `to` and a malformed question are `bad_inputs` errors that name the field (such as `questions[2].changed`); a replay that does not match its recording is a `replay` error that names the first state tick that differs (one past the tick `verify` reports, which counts inputs). The list is on [Errors](../agent/errors.md#errors-of-query-branch-repro-and-goals). A long query reports progress and can be cancelled (see [Long calls, files and one server](../agent/operations.md)).

## Probes: what the state does not hold

The state holds where an enemy is, not what it saw before it chose. A game publishes such decision details as probes. `ctx.probe(kind, id, closure)` names the decision (`"wanderer.step"`), says which one made it (the wanderer's index) and gives a closure that builds its JSON. The closure runs only while a query asks about that probe; in play, in tests and in every other run the call does one check and nothing else, and a probe is never hashed or recorded. Lantern's wanderers do this:

```rust,fragment
use linterna::game::probe::json;

let to = wanderer_step(&s.maze, at, came_from, target, r);
ctx.probe("wanderer.step", i as u32, || {
    json!({"at": at, "came_from": came_from, "target": target, "roll": r, "chose": to})
});
```

`json` is `linterna::game::probe::json` (the `serde_json` macro), so a game needs no other dependency for it. A probe must only read: capture shared references and touch no global or interior-mutable state. A probe that changes the state makes the query fail as a replay that no longer matches. Ask for `{"probes": {}}` to see every kind a game probes, then narrow by `kind` and `id` (`kind` may not be empty when given). A `probes` question counts the probes it left out past 1,024 a tick in `dropped`.

## From the library

The conditions are `linterna::game::query::Condition` (`Condition::parse("/alive == true")`), and the same module has `first_tick::<G>(&replay, &cond)`, `spans::<G>(&replay, &cond)` and `count::<G>(&replay, &cond)` for a replay a test holds (each has an `_in` form for a replay with content packs). The agent command is the way to ask the several kinds of question at once.
