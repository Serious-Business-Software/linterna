# Linterna lobby and relay protocol

Version 1. This is the protocol of rules 29 to 32 of `docs/superpowers/specs/2026-12-14-rollback-netcode-contract.md`: how a game's members find each other by a join code and exchange datagrams through a relay. Any server that speaks it works with every Linterna build. Three implement it: `netplay::lobby::rooms::Rooms` (the reference, used in-process by `MemoryRelay`), the development server (`linterna netplay-server`, `netplay_native::devserver`) and the Cloudflare adapter (`cloud/netplay-relay/`, a Worker and one Durable Object per room).

The relay forwards bytes. It never reads a datagram, never decides anything about a game, and a game's state never depends on it: every peer simulates the same ticks from the same confirmed inputs, and checksums catch any difference.

This first version carries what two to four players need to start and play a match. Later versions add frames (signaling for WebRTC, readiness, removing a member, ICE servers, spectators and late joins) without changing the frames below; a server answers a frame it does not know with `bad_frame`, so a client can tell what its server supports.

## Connecting

One WebSocket per member.

- `GET <base>/v1/rooms/new` creates a room. The server draws its code.
- `GET <base>/v1/rooms/<CODE>` joins the room with that code.

`<base>` is the provider's URL, for example `ws://127.0.0.1:9300` for the development server or `wss://relay.example.com` for a deployment. The code in the path is normalized before lookup: ASCII letters are uppercased and spaces and dashes are removed, so `k7mq-2x` reaches `K7MQ2X`.

A request to any other path is answered 404. A request that is not a WebSocket upgrade is refused with a 4xx status (the development server answers 400, the Cloudflare adapter 426).

## Join codes

A code is 6 characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no `I`, `L`, `O`, `0` or `1`). A code that is not 6 such characters after normalization never names a room. The server draws codes from its own randomness; a code that names a live room is drawn again, at most 8 times, after which the server answers `busy`.

## Frames

Text frames carry JSON objects with a `type` field. Each frame is marked `<!-- frame -->` before its example below; the protocol's tests parse those examples. A text frame is at most 16 KiB. Unknown fields and unknown types are refused (`bad_frame`). Binary frames carry relayed datagrams.

### The client's first frame

Within 5 seconds of the socket opening, the client sends `hello`. Until the server has answered `joined`, every other frame is refused with `bad_frame`.

<!-- frame -->
```json
{"type": "hello", "protocol": 1, "game": "pong", "name": "Ada", "slots": 1, "max_slots": 2, "links": 0}
```

- `protocol`: 1. A server that speaks another version answers `protocol`.
- `game`: the game's name, 1 to 32 bytes of `a` to `z`, `0` to `9`, `_` and `-`. A joiner whose game differs from the room's is refused with `wrong_game`.
- `name`: the display name, 1 to 24 characters counted in Unicode scalar values (Rust `chars()`, JavaScript `[...name].length`), no characters of general category Cc (U+0000 to U+001F and U+007F to U+009F), no lone surrogates (a JSON escape such as `\ud800` is refused; JavaScript relays check `isWellFormed()`), not unique, shown only to the room.
- `slots`: how many player slots this member wants, 1 to 4. Version 1 refuses 0 (a spectator) with `spectators_unsupported`.
- `max_slots`: the game's most player slots (its `Netplay` maximum), 1 to 4, at least `slots`. The room keeps its creator's value and refuses a join that would take the room past it with `room_full`. A joiner's value is checked for range only.
- `links`: the direct links this build can open (bit 0 WebRTC, bit 1 UDP on the LAN). Version 1 uses the relay only and passes the value on to the other members unchanged.

### The server's answers

`joined` goes to the member that just connected. `me` is its `PeerId`, assigned by the server from 1 upward and never reused within a room; ids `0xFFFD` to `0xFFFF` are never assigned (they name groups), and a room that would need one refuses the join with `room_full`. The member that created the room is its host. `members` lists everyone in the room, the new member included, in the order they joined. `match_id` is `null` until the host starts a match.

<!-- frame -->
```json
{"type": "joined", "me": 2, "host": 1, "code": "K7MQ2X", "members": [{"peer": 1, "name": "Ada", "slots": 1, "links": 0}, {"peer": 2, "name": "Grace", "slots": 1, "links": 0}], "match_id": null}
```

`member_joined` and `member_left` go to every other member.

<!-- frame -->
```json
{"type": "member_joined", "member": {"peer": 2, "name": "Grace", "slots": 1, "links": 0}}
```

<!-- frame -->
```json
{"type": "member_left", "peer": 2}
```

The host starts the match with `start`. Its `match_id` is a 64-bit unsigned number written as a canonical decimal string (1 to 20 digits, no leading zeros, at most 18446744073709551615), because JavaScript numbers lose precision above 2^53.

<!-- frame -->
```json
{"type": "start", "match_id": "12345678901234567890"}
```

Every member, the host included, then receives `starting` with the same id and the members at that moment. From then on the room refuses new members with `already_started`.

<!-- frame -->
```json
{"type": "starting", "match_id": "12345678901234567890", "members": [{"peer": 1, "name": "Ada", "slots": 1, "links": 0}, {"peer": 2, "name": "Grace", "slots": 1, "links": 0}]}
```

`error` reports a refusal. When `fatal` is true the server closes the socket after sending it.

<!-- frame -->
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
| `busy` | No free code was found for a new room, the server holds its most rooms, or this address already made its most live rooms | yes |
| `expired` | The room reached its 6-hour lifetime | yes |
| `not_host` | `start` from a member that is not the host | no |
| `already_starting` | A second `start` | no |

### Relay frames

A binary frame from a client is a 2-byte little-endian destination followed by one datagram of 1 to 1200 bytes. The destination is a member's `PeerId` or a group:

| Destination | Delivered to |
|---|---|
| a `PeerId` | that member, if it is in the room (otherwise the frame is dropped) |
| `0xFFFF` | every other member |
| `0xFFFE` | every other member that asked for at least one slot |
| `0xFFFD` | every spectator (none in version 1) |

The server delivers each copy as a 2-byte little-endian sender, the `PeerId` of the connection the frame came from, followed by the same datagram. The server never reads a sender from the client, so a member cannot speak for another (rule 36a).

A binary frame shorter than 3 bytes or longer than 1202 bytes closes the socket with `bad_frame`. Each member may send at most 240 frames in any rolling second, text frames after `joined` and relay frames together; a frame to a group counts once. The server drops the excess silently, so a flood of `start` frames earns no answers. The relay is unreliable in effect: a server under load may drop frames, and the protocol above it (the netplay crate's reliable channel and input redundancy) tolerates that.

Each connection's frames are delivered in the order the server produced them, text and binary together, so a member always sees `starting` before any datagram another member sent after its own `starting`.

## Rooms

- A room belongs to one game, the one named in its creator's `hello`.
- It holds at most 4 slots of players (version 1 has no spectators).
- When a member's socket closes, the others get `member_left`. If the host leaves before `start`, no one can start the room: the members still in it stay connected (and should leave and make a new room), and anyone who joins afterwards is refused with `host_left`. (Host hand-over is a later version.)
- A room expires 10 minutes after its last member leaves or 6 hours after it was made, whichever comes first, and stores nothing afterwards. Its code may then be drawn again. A room whose creator leaves before anyone else joined is removed at once.
- A server may limit the live rooms one client address has made (the reference server allows 8) and answers `busy` past it.

## Trust

The server assigns `PeerId`s and the host role and authenticates nothing else. It sees codes, display names, the game's name and relayed bytes, and keeps none of them after a room expires.
