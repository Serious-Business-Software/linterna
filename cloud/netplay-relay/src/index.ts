// The Cloudflare adapter of the Linterna lobby and relay protocol (the engine's docs/netplay-protocol.md): this
// Worker routes each WebSocket to the Durable Object of its room, named by the join code. It forwards bytes and
// decides nothing about a game.

import { Hono } from "hono";
import { CODE_TRIES, errorFrame, normalizeCode, randomCode } from "./protocol";

export { RoomLimits } from "./limits";
export { RelayRoom } from "./room";

export type Env = {
  ROOMS: DurableObjectNamespace;
  LIMITS: DurableObjectNamespace<import("./limits").RoomLimits>;
  CREATE_LIMIT: RateLimit;
  JOIN_LIMIT: RateLimit;
  HELLO_TIMEOUT_MS: string;
  EMPTY_ROOM_MS: string;
  ROOM_LIFETIME_MS: string;
};

const app = new Hono<{ Bindings: Env }>();

const isUpgrade = (req: Request) => req.headers.get("Upgrade")?.toLowerCase() === "websocket";

/** Accepts the upgrade here, sends one fatal error and closes: for answers that need no room. */
function refuse(reason: string): Response {
  const pair = new WebSocketPair();
  const [client, server] = [pair[0], pair[1]];
  server.accept();
  server.send(errorFrame(reason, true));
  server.close(1000, reason);
  return new Response(null, { status: 101, webSocket: client });
}

/**
 * Whether the address of `req` may open another socket of this kind: the rate-limit bindings allow each address a
 * few creates and joins a minute (see wrangler.jsonc), so nobody can open rooms without end or guess codes quickly.
 * Cloudflare always sets CF-Connecting-IP on public traffic; a request without it (the tests) is not limited.
 */
async function allowed(limiter: RateLimit, req: Request): Promise<boolean> {
  const ip = req.headers.get("CF-Connecting-IP");
  return ip === null || (await limiter.limit({ key: ip })).success;
}

/**
 * Forwards the upgrade to the room `code`'s object. The Worker sets the intent and the client's address itself,
 * replacing anything the client sent.
 */
function forward(env: Env, req: Request, code: string, intent: "create" | "join"): Promise<Response> {
  const headers = new Headers(req.headers);
  headers.set("x-relay-intent", intent);
  headers.set("x-relay-code", code);
  headers.set("x-relay-ip", req.headers.get("CF-Connecting-IP") ?? "");
  const stub = env.ROOMS.get(env.ROOMS.idFromName(code));
  return stub.fetch(new Request(req.url, { headers }));
}

app.get("/v1/rooms/new", async (c) => {
  if (!isUpgrade(c.req.raw)) return c.text("this is a WebSocket endpoint", 426);
  if (!(await allowed(c.env.CREATE_LIMIT, c.req.raw))) return refuse("busy");
  // An object answers 409 while its code is live (a room, or a creator that has not said hello yet).
  for (let i = 0; i < CODE_TRIES; i++) {
    const res = await forward(c.env, c.req.raw, randomCode(), "create");
    if (res.status !== 409) return res;
  }
  return refuse("busy");
});

app.get("/v1/rooms/:code", async (c) => {
  if (!isUpgrade(c.req.raw)) return c.text("this is a WebSocket endpoint", 426);
  if (!(await allowed(c.env.JOIN_LIMIT, c.req.raw))) return refuse("busy");
  const code = normalizeCode(c.req.param("code"));
  // A malformed code names no room, so no object is touched.
  if (code === null) return refuse("no_such_room");
  return forward(c.env, c.req.raw, code, "join");
});

app.notFound((c) => c.text("not found", 404));

export default app;
