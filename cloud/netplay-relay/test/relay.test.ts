// The Cloudflare adapter against docs/netplay-protocol.md. The cases follow the engine's relay_rooms.rs and
// relay_traffic.rs and are named alike, so a reader can match them.

import { SELF } from "cloudflare:test";
import { describe, expect, it } from "vitest";

const BASE = "https://relay.test";
type Frame = Record<string, unknown>;

/** One client socket: what it received, in order, and whether it closed. */
class Client {
  inbox: (Frame | Uint8Array)[] = [];
  closed = false;
  constructor(public ws: WebSocket) {
    ws.binaryType = "arraybuffer";
    ws.addEventListener("message", (e) => {
      this.inbox.push(typeof e.data === "string" ? (JSON.parse(e.data) as Frame) : new Uint8Array(e.data as ArrayBuffer));
    });
    ws.addEventListener("close", () => {
      this.closed = true;
    });
  }

  send(frame: Frame | string): void {
    this.ws.send(typeof frame === "string" ? frame : JSON.stringify(frame));
  }

  /** The next message, waiting at most 3 seconds. */
  async next(): Promise<Frame | Uint8Array> {
    await until(() => this.inbox.length > 0, "a message");
    return this.inbox.shift()!;
  }

  async nextFrame(): Promise<Frame> {
    const m = await this.next();
    if (m instanceof Uint8Array) throw new Error(`expected a text frame, got ${m.length} bytes`);
    return m;
  }

  async nextBinary(): Promise<Uint8Array> {
    const m = await this.next();
    if (!(m instanceof Uint8Array)) throw new Error(`expected a binary frame, got ${JSON.stringify(m)}`);
    return m;
  }

  /** Expects a fatal error with `reason`, then the close. */
  async refusedWith(reason: string): Promise<void> {
    expect(await this.nextFrame()).toEqual({ type: "error", reason, fatal: true });
    await until(() => this.closed, "the close");
  }
}

async function until(done: () => boolean, what: string, ms = 3000): Promise<void> {
  const deadline = Date.now() + ms;
  while (!done()) {
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`);
    await new Promise((r) => setTimeout(r, 5));
  }
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function open(path: string, ip?: string): Promise<Client> {
  const headers: Record<string, string> = { Upgrade: "websocket" };
  if (ip !== undefined) headers["CF-Connecting-IP"] = ip;
  const res = await SELF.fetch(`${BASE}${path}`, { headers });
  expect(res.status).toBe(101);
  const ws = res.webSocket!;
  ws.accept();
  return new Client(ws);
}

const hello = (name: string, slots = 1, game = "pong", max_slots = 4): Frame => ({
  type: "hello", protocol: 1, game, name, slots, max_slots, links: 0,
});

/** A room with its host joined: the code and the host's socket. */
async function create(max_slots = 4): Promise<{ code: string; host: Client }> {
  const host = await open("/v1/rooms/new");
  host.send(hello("Ada", 1, "pong", max_slots));
  const joined = await host.nextFrame();
  expect(joined.type).toBe("joined");
  return { code: joined.code as string, host };
}

async function join(code: string, name: string, slots = 1): Promise<Client> {
  const c = await open(`/v1/rooms/${code}`);
  c.send(hello(name, slots));
  return c;
}

describe("routing", () => {
  it("answers 404 off the protocol's paths and 426 without an upgrade", async () => {
    expect((await SELF.fetch(`${BASE}/`)).status).toBe(404);
    expect((await SELF.fetch(`${BASE}/v1/other`, { headers: { Upgrade: "websocket" } })).status).toBe(404);
    expect((await SELF.fetch(`${BASE}/v1/rooms/new`)).status).toBe(426);
    expect((await SELF.fetch(`${BASE}/v1/rooms/K7MQ2X`)).status).toBe(426);
  });
});

describe("rooms", () => {
  it("create_join_member_events_and_start", async () => {
    const host = await open("/v1/rooms/new");
    host.send(hello("Ada"));
    const joined = await host.nextFrame();
    expect(joined).toMatchObject({ type: "joined", me: 1, host: 1, match_id: null });
    expect(joined.members).toEqual([{ peer: 1, name: "Ada", slots: 1, links: 0 }]);
    const code = joined.code as string;
    expect(code).toMatch(/^[ABCDEFGHJKMNPQRSTUVWXYZ23456789]{6}$/);
    // The path's code is normalized: lowercase with a dash reaches the same room.
    const typed = `${code.slice(0, 3).toLowerCase()}-${code.slice(3)}`;
    const guest = await join(typed, "Grace");
    const guestJoined = await guest.nextFrame();
    expect(guestJoined).toMatchObject({ type: "joined", me: 2, host: 1, code });
    expect(guestJoined.members).toEqual([
      { peer: 1, name: "Ada", slots: 1, links: 0 },
      { peer: 2, name: "Grace", slots: 1, links: 0 },
    ]);
    expect(await host.nextFrame()).toEqual({ type: "member_joined", member: { peer: 2, name: "Grace", slots: 1, links: 0 } });
    host.send({ type: "start", match_id: "18446744073709551615" });
    for (const c of [host, guest]) {
      const starting = await c.nextFrame();
      expect(starting).toMatchObject({ type: "starting", match_id: "18446744073709551615" });
      expect((starting.members as Frame[]).map((m) => m.peer)).toEqual([1, 2]);
    }
    host.send({ type: "start", match_id: "2" });
    expect(await host.nextFrame()).toEqual({ type: "error", reason: "already_starting", fatal: false });
    guest.send({ type: "start", match_id: "3" });
    expect(await guest.nextFrame()).toEqual({ type: "error", reason: "not_host", fatal: false });
    const late = await join(code, "Late");
    await late.refusedWith("already_started");
  });

  it("refusals", async () => {
    const nowhere = await open("/v1/rooms/ZZZZZZ");
    await nowhere.refusedWith("no_such_room");
    const malformed = await open("/v1/rooms/not-a-code");
    await malformed.refusedWith("no_such_room");
    const { code, host } = await create();
    const cases: [Frame | string, string][] = [
      [hello("X", 1, "tag"), "wrong_game"],
      [hello("X", 4), "room_full"],
      [hello("X", 0), "spectators_unsupported"],
      [hello(""), "bad_hello"],
      [hello("A\u0085"), "bad_hello"],
      [{ ...hello("X"), protocol: 2 }, "protocol"],
      [{ ...hello("X"), extra: true }, "bad_frame"],
      [{ type: "start", match_id: "1" }, "bad_frame"],
      [{ type: "start", match_id: "01" }, "bad_frame"],
      ["{", "bad_frame"],
      [`{"type":"hello","name":"${"x".repeat(17000)}"}`, "bad_frame"],
    ];
    for (const [frame, reason] of cases) {
      const c = await open(`/v1/rooms/${code}`);
      c.send(frame);
      await c.refusedWith(reason);
    }
    // A name of 24 scalar values (not bytes) is fine.
    const wide = await join(code, "\u{1F600}".repeat(24));
    expect((await wide.nextFrame()).type).toBe("joined");
    expect((await host.nextFrame()).type).toBe("member_joined");
    host.send(hello("Again"));
    await host.refusedWith("bad_frame");
  });

  it("member_left_and_a_room_whose_host_left", async () => {
    const { code, host } = await create();
    const b = await join(code, "B");
    await b.nextFrame();
    await host.nextFrame();
    b.ws.close(1000, "bye");
    expect(await host.nextFrame()).toEqual({ type: "member_left", peer: 2 });
    const c = await join(code, "C");
    expect(await c.nextFrame()).toMatchObject({ type: "joined", me: 3 });
    await host.nextFrame();
    host.ws.close(1000, "bye");
    expect(await c.nextFrame()).toEqual({ type: "member_left", peer: 1 });
    const d = await join(code, "D");
    await d.refusedWith("host_left");
    await sleep(50);
    expect(c.inbox).toEqual([]);
  });

  it("the_creators_max_slots_caps_the_room", async () => {
    const { code } = await create(2);
    const b = await join(code, "B");
    expect((await b.nextFrame()).type).toBe("joined");
    const c = await join(code, "C");
    await c.refusedWith("room_full");
  });
});

describe("traffic", () => {
  it("relay_stamps_the_sender_and_fans_out_groups", async () => {
    const { code, host } = await create();
    const b = await join(code, "B");
    await b.nextFrame();
    const c = await join(code, "C");
    await c.nextFrame();
    await host.nextFrame();
    await host.nextFrame();
    await b.nextFrame();
    // To one member: only that member gets it, stamped with the real sender.
    b.ws.send(new Uint8Array([3, 0, 7, 8]));
    expect(await c.nextBinary()).toEqual(new Uint8Array([2, 0, 7, 8]));
    // To every other member, and to every other player.
    for (const group of [0xffff, 0xfffe]) {
      host.ws.send(new Uint8Array([group & 0xff, group >> 8, 9]));
      expect(await b.nextBinary()).toEqual(new Uint8Array([1, 0, 9]));
      expect(await c.nextBinary()).toEqual(new Uint8Array([1, 0, 9]));
    }
    // To spectators (none) and to an id not in the room: dropped. Never back to the sender.
    host.ws.send(new Uint8Array([0xfd, 0xff, 1]));
    host.ws.send(new Uint8Array([9, 0, 1]));
    await sleep(50);
    expect([host.inbox, b.inbox, c.inbox]).toEqual([[], [], []]);
    // A frame of the wrong size closes the socket.
    c.ws.send(new Uint8Array(1203));
    await c.refusedWith("bad_frame");
    expect(await host.nextFrame()).toEqual({ type: "member_left", peer: 3 });
  });

  it("binary_frames_before_hello_are_refused", async () => {
    const { code } = await create();
    const c = await open(`/v1/rooms/${code}`);
    c.ws.send(new Uint8Array([1, 0, 1]));
    await c.refusedWith("bad_frame");
  });

  it("text_frames_count_against_the_rate_limit", async () => {
    const { code, host } = await create();
    const b = await join(code, "B");
    await b.nextFrame();
    await host.nextFrame();
    // A flood of start frames from a guest earns at most 240 answers a second; the rest are dropped silently.
    for (let i = 0; i < 1000; i++) b.send({ type: "start", match_id: "1" });
    await sleep(300);
    const answers = b.inbox.length;
    expect(answers).toBeGreaterThan(0);
    expect(answers).toBeLessThan(1000);
    expect(b.closed).toBe(false);
  });

  it("hello_timeout_and_expiry", async () => {
    // The test config shortens the hello timeout to 300 ms and the empty-room expiry to 400 ms.
    const silent = await open("/v1/rooms/new");
    await silent.refusedWith("hello_timeout");
    const { code, host } = await create();
    host.ws.close(1000, "bye");
    await sleep(1200);
    const after = await open(`/v1/rooms/${code}`);
    await after.refusedWith("no_such_room");
  });
});

// OP-16: abuse limits. Each case uses its own address, since the rate limiters and RoomLimits outlive a case.
describe("limits", () => {
  /** Opens a create socket from `ip` and says hello: the host's socket and the server's first reply. */
  async function createFrom(ip: string): Promise<{ host: Client; reply: Frame }> {
    const host = await open("/v1/rooms/new", ip);
    host.send(hello("Ada"));
    return { host, reply: await host.nextFrame() };
  }

  const busy = { type: "error", reason: "busy", fatal: true };

  it("creates_past_the_rate_limit_are_busy", async () => {
    for (let i = 0; i < 10; i++) (await open("/v1/rooms/new", "203.0.113.10")).ws.close();
    await (await open("/v1/rooms/new", "203.0.113.10")).refusedWith("busy");
  });

  it("joins_past_the_rate_limit_are_busy", async () => {
    for (let i = 0; i < 30; i++) await (await open("/v1/rooms/K7MQ2X", "203.0.113.11")).refusedWith("no_such_room");
    await (await open("/v1/rooms/K7MQ2X", "203.0.113.11")).refusedWith("busy");
  });

  it("one_address_holds_at_most_its_rooms", async () => {
    for (let i = 0; i < 8; i++) expect((await createFrom("203.0.113.12")).reply.type).toBe("joined");
    expect((await createFrom("203.0.113.12")).reply).toEqual(busy);
    expect((await createFrom("203.0.113.13")).reply.type).toBe("joined");
  });

  it("a_room_its_creator_left_alone_goes_at_once", async () => {
    const { host, reply } = await createFrom("203.0.113.14");
    expect(reply.type).toBe("joined");
    host.ws.close();
    await until(() => host.closed, "the close");
    await sleep(50);
    await (await open(`/v1/rooms/${reply.code as string}`)).refusedWith("no_such_room");
  });

  it("leaving_frees_a_place_for_the_same_address", async () => {
    const hosts: Client[] = [];
    for (let i = 0; i < 8; i++) {
      const { host, reply } = await createFrom("203.0.113.15");
      expect(reply.type).toBe("joined");
      hosts.push(host);
    }
    const first = hosts[0]!;
    first.ws.close();
    await until(() => first.closed, "the close");
    await sleep(50);
    expect((await createFrom("203.0.113.15")).reply.type).toBe("joined");
  });
});
