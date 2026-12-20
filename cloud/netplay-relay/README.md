# netplay-relay

The Cloudflare adapter of the Linterna lobby and relay protocol (`docs/netplay-protocol.md` in this repository): a Worker that routes each WebSocket to one Durable Object per room, named by its join code. It forwards bytes between the members of a room and decides nothing about a game; the engine's rollback netcode keeps every member's simulation identical.

- `src/index.ts`: the Hono Worker. `GET /v1/rooms/new` draws a code and asks that code's object to create the room (an object whose code is live answers 409 and the Worker draws again, at most 8 times, then answers `busy` itself). `GET /v1/rooms/<code>` normalizes the code and forwards the join; a malformed code gets `no_such_room` without touching an object. Other paths are 404; a request that is not a WebSocket upgrade is 426.
- `src/room.ts`: `RelayRoom`, the Durable Object. It follows the engine's reference server (`netplay::lobby::rooms::Rooms`) rule for rule, with the WebSocket Hibernation API, member records in socket attachments, room metadata in storage, and one alarm for the hello timeout, the empty-room expiry and the 6-hour lifetime.
- `src/protocol.ts`: the frames, codes and checks, the same as `netplay::lobby::frames`.

## Working on it

```bash
npm install
```

```bash
npm test
```

```bash
npm run typecheck
```

`npm test` runs the protocol tests in a local workerd (`@cloudflare/vitest-plugin`); nothing reaches Cloudflare. To play through it locally, run `npx wrangler dev --port 8799`, then from the repository root `cargo run -p netplay_native --example relay_check -- ws://127.0.0.1:8799` (two Pong members play 240 ticks and must agree on the confirmed hash), or `linterna online pong --relay ws://127.0.0.1:8799 --host` and the same with `--join CODE`.

## Deploying (not done by this repository)

Deploying needs the owner's decision and account. What it takes:

- A Cloudflare account. Durable Objects with SQLite storage, which this uses, are available on the Workers Free plan within its limits and on Workers Paid.
- `npx wrangler deploy` from this folder, with an API token scoped to Workers Scripts (edit) on that account. The migration in `wrangler.jsonc` creates the `RelayRoom` class on first deploy.
- Optionally a route or custom domain (for example `relay.<domain>`); otherwise the `workers.dev` URL serves it. Pages and native builds then use `wss://<host>`: the Pong page takes `?relay=wss://<host>`, and `linterna online` takes `--relay wss://<host>`.
- No secrets, no other resources: no KV, D1, R2 or TURN.
- Costs: Worker requests (one per connection), Durable Object requests (each WebSocket message counts, at the discounted WebSocket rate) and duration (hibernation keeps idle rooms near zero). A Pong match sends about 60 to 120 small frames per second per player through its room's object.
