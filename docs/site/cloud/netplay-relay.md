---
title: "Online play: the relay protocol and the Cloudflare adapter"
weight: 20
description: "The lobby and relay protocol that online play speaks (WebSocket rooms, join codes, frames, limits, errors) and the Cloudflare Worker adapter that implements it: what it forwards, its abuse limits and how to deploy it."
engine_version: "%%ENGINE_VERSION%%"
---

This page describes the protocol between a game's online client and a relay, so you can run, build or check a relay. A relay finds the members of a game by a join code and forwards datagrams between them. It never reads a datagram, never decides anything about a game, and a game's state never depends on it: every member simulates the same ticks from the same confirmed inputs, and checksums catch any difference. For how a game turns online play on and how to try it, see [Online play](../build/online-play.md).

Three servers speak this protocol, and any of them works with every client: the engine's reference room logic (`netplay::lobby::rooms::Rooms`, used in the process by `MemoryRelay`), the development server (`linterna netplay-server`, plain `ws://`) and the Cloudflare adapter in `cloud/netplay-relay/` of the engine repository. The adapter is written and tested in the engine repository but not deployed by it: there is no public relay address in these docs, so to play across the internet you deploy one (see [Deploying](#deploying)) or run the development server on a machine both players can reach.

This is protocol version 1. It carries what two to four players need to start and play a match. Later versions add frames without changing these (signaling, readiness, removing a member, spectators and late joins), and a server answers a frame it does not know with `bad_frame`, so a client can tell what its server supports.

## Connecting

One WebSocket per member.

- `GET <base>/v1/rooms/new` creates a room. The server draws its code.
- `GET <base>/v1/rooms/<CODE>` joins the room with that code.

`<base>` is the provider's URL, such as `ws://127.0.0.1:9300` for the development server or `wss://relay.example.com` for a deployment. The code in the path is normalized before lookup: ASCII letters are uppercased and spaces and dashes are removed, so `k7mq-2x` reaches `K7MQ2X`. A request to any other path is answered 404. A request that is not a WebSocket upgrade is refused with a 4xx status (the development server answers 400, the Cloudflare adapter 426).

A code is 6 characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no `I`, `L`, `O`, `0` or `1`). A text that is not 6 such characters after normalization never names a room. The server draws codes from its own randomness; a code that names a live room is drawn again, at most 8 times, after which the server answers `busy`.

## Frames

Text frames carry JSON objects with a `type` field, at most 16 KiB each. Unknown fields and unknown types are refused with `bad_frame`. Binary frames carry relayed datagrams.

The client's first frame, sent within 5 seconds of the socket opening, is `hello`. Until the server has answered `joined`, every other frame is refused with `bad_frame`.

```json
{"type": "hello", "protocol": 1, "game": "pong", "name": "Ada", "slots": 1, "max_slots": 2, "links": 0}
```

- `protocol`: 1. A server that speaks another version answers `protocol`.
- `game`: the game's name, 1 to 32 bytes of `a` to `z`, `0` to `9`, `_` and `-`. A joiner whose game differs from the room's is refused with `wrong_game`.
- `name`: the display name, 1 to 24 characters (Unicode scalar values), with no control characters and no lone surrogates. It need not be unique and is shown only to the room.
- `slots`: how many player slots this member wants, 1 to 4. Version 1 refuses 0 (a spectator) with `spectators_unsupported`.
- `max_slots`: the game's most player slots (its `Netplay` maximum), 1 to 4, at least `slots`. The room keeps its creator's value and refuses a join that would take the room past it with `room_full`.
- `links`: the direct links this build can open (bit 0 WebRTC, bit 1 UDP on the LAN). Version 1 uses the relay only and passes the value on to the other members unchanged.

The server answers with these frames. `joined` goes to the member that just connected. `me` is its id, assigned by the server from 1 upward and never reused within a room; the ids `0xFFFD` to `0xFFFF` name groups and are never assigned. The member that created the room is its host. `members` lists everyone in the room, the new member included, in the order they joined.

```json
{"type": "joined", "me": 2, "host": 1, "code": "K7MQ2X", "members": [{"peer": 1, "name": "Ada", "slots": 1, "links": 0}, {"peer": 2, "name": "Grace", "slots": 1, "links": 0}], "match_id": null}
```

`member_joined` and `member_left` go to every other member:

```json
{"type": "member_joined", "member": {"peer": 2, "name": "Grace", "slots": 1, "links": 0}}
```

```json
{"type": "member_left", "peer": 2}
```

The host starts the match with `start`. Its `match_id` is a 64-bit unsigned number written as a decimal string of 1 to 20 digits with no leading zeros, because JavaScript numbers lose precision above 2^53:

```json
{"type": "start", "match_id": "12345678901234567890"}
```

Every member, the host included, then receives `starting` with the same id and the members at that moment. From then on the room refuses new members with `already_started`.

```json
{"type": "starting", "match_id": "12345678901234567890", "members": [{"peer": 1, "name": "Ada", "slots": 1, "links": 0}, {"peer": 2, "name": "Grace", "slots": 1, "links": 0}]}
```

`error` reports a refusal. When `fatal` is true the server closes the socket after sending it:

```json
{"type": "error", "reason": "no_such_room", "fatal": true}
```

| `reason` | When | Fatal |
|---|---|---|
| `no_such_room` | The code names no live room | yes |
| `room_full` | The member's slots would take the room past its `max_slots`, or the room has used every member id below `0xFFFD` | yes |
| `wrong_game` | The `hello` names another game than the room's | yes |
| `already_started` | The room's match has started | yes |
| `host_left` | The room's host has left, so its match can never start | yes |
| `spectators_unsupported` | `slots` is 0 | yes |
| `protocol` | `protocol` is not 1 | yes |
| `bad_hello` | A field of `hello` is out of range | yes |
| `hello_timeout` | No `hello` within 5 seconds | yes |
| `bad_frame` | Malformed JSON, an unknown type or field, a frame before `joined`, a binary frame of the wrong size | yes |
| `busy` | No free code was found for a new room, the server holds its most rooms, this address already made its most live rooms, or (on the Cloudflare adapter) the address is over its rate limit | yes |
| `expired` | The room reached its 6-hour lifetime | yes |
| `not_host` | `start` from a member that is not the host | no |
| `already_starting` | A second `start` | no |

## Relaying datagrams

A binary frame from a client is a 2-byte little-endian destination followed by one datagram of 1 to 1200 bytes. The destination is a member's id or a group:

| Destination | Delivered to |
|---|---|
| a member's id | that member, if it is in the room (otherwise the frame is dropped) |
| `0xFFFF` | every other member |
| `0xFFFE` | every other member that asked for at least one slot |
| `0xFFFD` | every spectator (none in version 1) |

The server delivers each copy as a 2-byte little-endian sender, the id of the connection the frame came from, followed by the same datagram. The server never reads a sender from the client, so a member cannot speak for another. A binary frame shorter than 3 bytes or longer than 1202 bytes closes the socket with `bad_frame`.

Each member may send at most 240 frames in any rolling second, text frames after `joined` and relay frames together; a frame to a group counts once. The server drops the excess silently, so a flood of `start` frames earns no answers. The relay is unreliable in effect: a server under load may drop frames, and the netcode above it (a reliable channel and input redundancy) tolerates that. Each connection's frames are delivered in the order the server produced them, text and binary together, so a member always sees `starting` before any datagram another member sent after its own `starting`.

## Rooms

- A room belongs to one game, the one named in its creator's `hello`, and holds at most 4 player slots.
- When a member's socket closes, the others get `member_left`. If the host leaves before `start`, no one can start the room: the members still in it stay connected, and anyone who joins afterwards is refused with `host_left`. There is no host hand-over in version 1.
- A room expires 10 minutes after its last member leaves or 6 hours after it was made, whichever comes first, and stores nothing afterwards. Its code may then be drawn again. A room whose creator leaves before anyone else joined is removed at once.
- A server may limit the live rooms one client address has made. The reference server and the Cloudflare adapter allow 8 per address, and answer `busy` past it.

The server assigns ids and the host role and authenticates nothing else. It sees codes, display names, the game's name and relayed bytes, and keeps none of them after a room expires. Use `wss://` for anything that is not one machine or a trusted network: on plain `ws://` anyone on the path can read and change inputs (see [Trust](../build/online-play.md#trust)).

## The Cloudflare adapter

`cloud/netplay-relay/` in the engine repository is a Worker written with Hono that routes each WebSocket to one Durable Object per room, named by its join code. It forwards bytes between the members of a room and decides nothing about a game.

- `GET /v1/rooms/new` draws a code and asks that code's object to create the room. An object whose code is live answers 409 and the Worker draws again, at most 8 times, then answers `busy` itself. `GET /v1/rooms/<code>` normalizes the code and forwards the join; a malformed code gets `no_such_room` without touching an object. Other paths are 404, and a request that is not a WebSocket upgrade is 426.
- `RelayRoom`, the Durable Object, follows the engine's reference server rule for rule. It uses the WebSocket Hibernation API (member records in socket attachments, room data in storage) and one alarm for the hello timeout, the empty-room expiry and the 6-hour lifetime, so an idle room costs close to nothing.
- `RoomLimits`, one Durable Object named `global`, counts live rooms in all (4096) and per creator address (8). A room reserves its place when its creator says hello and releases it when it goes.

Abuse limits on the adapter:

- Rate limits per client address (`CF-Connecting-IP`), through the Workers rate-limiting bindings in `wrangler.jsonc`: 10 room creates and 30 joins a minute, then `busy`. The bindings count per Cloudflare location and are eventually consistent, so they stop floods, not every extra request. Joins are limited so nobody can guess codes quickly (31^6 is about 887 million codes).
- Room caps in code: 8 live rooms per address and 4096 in all.
- Per room, as in the protocol: 240 relay frames a second per member, 16 KiB text frames, a 5-second hello timeout, the 10-minute empty-room expiry and the 6-hour lifetime.
- Optionally, a WAF rate-limiting rule in the dashboard as a second layer that counts across all locations, for example `/v1/rooms/` paths at 60 requests per 10 seconds per address.

## Deploying

The engine repository does not deploy the adapter. Deploying needs your decision and your Cloudflare account. What it takes:

- A Cloudflare account. The adapter uses Durable Objects with SQLite storage, which are available on the Workers Free plan within its limits and on Workers Paid.
- `npx wrangler deploy` from `cloud/netplay-relay/`, with an API token scoped to Workers Scripts (edit) on that account. The migrations in `wrangler.jsonc` create the `RelayRoom` and `RoomLimits` classes on first deploy, and the rate-limiting bindings need nothing created beforehand.
- Optionally a route or custom domain such as `relay.example.com`; otherwise the `workers.dev` address serves it. Clients then use `wss://<host>`: the Pong page takes `?relay=wss://<host>` and `linterna online` takes `--relay wss://<host>`.
- No secrets and no other resources: no KV, D1, R2 or TURN.
- Costs are Worker requests (one per connection), Durable Object requests (each WebSocket message counts, at the discounted WebSocket rate) and duration (hibernation keeps idle rooms near zero). A Pong match sends about 60 to 120 small frames a second per player through its room's object.

To work on it locally, run `npm install` and `npm test` in that folder (the tests run in a local `workerd`, and nothing reaches Cloudflare), and `npx wrangler dev --port 8799` to serve it on your machine.

## Checking a relay

From the engine checkout, `cargo run -p netplay_native --example relay_check -- wss://relay.example.com` plays 240 ticks of Pong between two members through the relay, prints one JSON line and exits 0 only if both agree on the confirmed state hash. It works against a `ws://127.0.0.1:8799` address from `wrangler dev` too. You can also play it with `linterna online pong --relay ws://127.0.0.1:8799 --host` and the same with `--join CODE`.
