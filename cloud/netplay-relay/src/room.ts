// RelayRoom: one room of docs/netplay-protocol.md in a Durable Object, following the engine's reference server
// (netplay::lobby::rooms::Rooms) rule for rule. It uses the WebSocket Hibernation API: each socket's member record
// lives in its attachment and the room's metadata in storage, so a hibernated room wakes with everything it needs.

import { DurableObject } from "cloudflare:workers";
import type { Env } from "./index";
import {
  GROUP_MEMBERS,
  GROUP_PLAYERS,
  GROUP_SPECTATORS,
  MAX_ROOM_SLOTS,
  RELAY_FRAMES_PER_SEC,
  checkHello,
  decodeRelay,
  encodeRelay,
  errorFrame,
  parseClient,
  type Hello,
  type Member,
} from "./protocol";

/** The room, written when its creator's valid hello arrives. The host is always member 1. */
type Meta = {
  game: string;
  maxSlots: number;
  createdMs: number;
  nextId: number;
  matchId: string | null;
  emptiedMs: number | null;
  /** The room's code, for releasing its place in RoomLimits. */
  code: string;
};

/** One socket's record, kept in its attachment. `gone` marks a socket already handled as closed. */
type Att = {
  intent: "create" | "join";
  code: string;
  /** The client's address as the Worker saw it ("" without one). */
  ip: string;
  openedMs: number;
  joined: boolean;
  gone: boolean;
  peer: number;
  name: string;
  slots: number;
  links: number;
};

type Socket = { ws: WebSocket; att: Att };

const HOST = 1;
const member = (a: Att): Member => ({ peer: a.peer, name: a.name, slots: a.slots, links: a.links });

export class RelayRoom extends DurableObject<Env> {
  private meta: Meta | null = null;
  /** Frame times per socket for the rate limit; a woken room starts a fresh window. */
  private sent = new Map<WebSocket, number[]>();

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.blockConcurrencyWhile(async () => {
      this.meta = (await ctx.storage.get<Meta>("meta")) ?? null;
    });
  }

  async fetch(req: Request): Promise<Response> {
    const intent = req.headers.get("x-relay-intent");
    const code = req.headers.get("x-relay-code") ?? "";
    if (intent !== "create" && intent !== "join") return new Response("no intent", { status: 400 });
    // A code is live while it has a room or a creator that has not said hello yet.
    if (intent === "create" && (this.meta !== null || this.sockets().some((s) => s.att.intent === "create"))) {
      return new Response(null, { status: 409 });
    }
    const pair = new WebSocketPair();
    const [client, server] = [pair[0], pair[1]];
    if (intent === "join" && this.meta === null) {
      // No room here: answer and write nothing.
      server.accept();
      server.send(errorFrame("no_such_room", true));
      server.close(1000, "no_such_room");
      return new Response(null, { status: 101, webSocket: client });
    }
    this.ctx.acceptWebSocket(server);
    const ip = req.headers.get("x-relay-ip") ?? "";
    const att: Att = { intent, code, ip, openedMs: Date.now(), joined: false, gone: false, peer: 0, name: "", slots: 0, links: 0 };
    server.serializeAttachment(att);
    await this.schedule();
    return new Response(null, { status: 101, webSocket: client });
  }

  async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
    const att = ws.deserializeAttachment() as Att;
    if (att.gone) return;
    if (typeof message === "string") return this.text(ws, att, message);
    const relay = att.joined ? decodeRelay(new Uint8Array(message)) : null;
    if (relay === null) return this.fatal(ws, att, "bad_frame");
    if (!this.withinRate(ws)) return;
    // The sender is the connection's own id, never one the client wrote (rule 36a).
    const stamped = encodeRelay(att.peer, relay.datagram);
    for (const m of this.members()) {
      const wanted = relay.dest === GROUP_MEMBERS ? true
        : relay.dest === GROUP_PLAYERS ? m.att.slots > 0
        : relay.dest === GROUP_SPECTATORS ? m.att.slots === 0
        : m.att.peer === relay.dest;
      if (wanted && m.att.peer !== att.peer) this.say(m.ws, stamped);
    }
  }

  async webSocketClose(ws: WebSocket, code: number): Promise<void> {
    await this.leave(ws, ws.deserializeAttachment() as Att);
    try {
      ws.close(code === 1005 || code === 1006 ? 1000 : code, "closed");
    } catch {
      // Already closed.
    }
  }

  async webSocketError(ws: WebSocket): Promise<void> {
    await this.leave(ws, ws.deserializeAttachment() as Att);
  }

  /** One alarm serves every timer: hello timeouts, the empty-room expiry and the room's lifetime. */
  async alarm(): Promise<void> {
    const now = Date.now();
    for (const s of this.sockets()) {
      if (!s.att.joined && now >= s.att.openedMs + this.ms("HELLO_TIMEOUT_MS")) await this.fatal(s.ws, s.att, "hello_timeout");
    }
    const m = this.meta;
    const old = m !== null && now >= m.createdMs + this.ms("ROOM_LIFETIME_MS");
    const empty = m?.emptiedMs != null && now >= m.emptiedMs + this.ms("EMPTY_ROOM_MS");
    if (old || empty) {
      for (const s of this.sockets()) {
        s.att.gone = true;
        s.ws.serializeAttachment(s.att);
        this.say(s.ws, errorFrame("expired", true));
        this.shut(s.ws, "expired");
      }
      await this.remove();
    }
    await this.schedule();
  }

  private async text(ws: WebSocket, att: Att, text: string): Promise<void> {
    const frame = parseClient(text);
    if (frame?.type === "hello" && !att.joined) {
      const reason = checkHello(frame);
      return reason === null ? this.hello(ws, att, frame) : this.fatal(ws, att, reason);
    }
    if (frame?.type === "start" && att.joined) {
      if (this.withinRate(ws)) await this.start(ws, att, frame.match_id);
      return;
    }
    return this.fatal(ws, att, "bad_frame");
  }

  private async hello(ws: WebSocket, att: Att, h: Hello): Promise<void> {
    const now = Date.now();
    if (att.intent === "create") {
      if (this.meta !== null) return this.fatal(ws, att, "busy");
      if (att.ip !== "" && !(await this.limits().reserve(att.code, att.ip))) return this.fatal(ws, att, "busy");
      this.meta = { game: h.game, maxSlots: h.max_slots, createdMs: now, nextId: 1, matchId: null, emptiedMs: null, code: att.code };
    }
    const room = this.meta;
    if (room === null) return this.fatal(ws, att, "no_such_room");
    const others = this.members();
    const taken = others.reduce((sum, m) => sum + m.att.slots, 0);
    const hostHere = others.some((m) => m.att.peer === HOST);
    const reason = room.matchId !== null ? "already_started"
      : room.nextId > 1 && !hostHere ? "host_left"
      : room.game !== h.game ? "wrong_game"
      : taken + h.slots > Math.min(room.maxSlots, MAX_ROOM_SLOTS) || room.nextId >= GROUP_SPECTATORS ? "room_full"
      : null;
    if (reason !== null) return this.fatal(ws, att, reason);
    Object.assign(att, { joined: true, peer: room.nextId, name: h.name, slots: h.slots, links: h.links });
    ws.serializeAttachment(att);
    room.nextId += 1;
    room.emptiedMs = null;
    await this.save();
    const me = member(att);
    const members = [...others.map((m) => member(m.att)), me];
    this.say(ws, JSON.stringify({ type: "joined", me: me.peer, host: HOST, code: att.code, members, match_id: room.matchId }));
    const joined = JSON.stringify({ type: "member_joined", member: me });
    for (const m of others) this.say(m.ws, joined);
    await this.schedule();
  }

  private async start(ws: WebSocket, att: Att, matchId: string): Promise<void> {
    const room = this.meta;
    if (room === null) return;
    if (att.peer !== HOST) return this.say(ws, errorFrame("not_host", false));
    if (room.matchId !== null) return this.say(ws, errorFrame("already_starting", false));
    room.matchId = matchId;
    await this.save();
    const members = this.members();
    const starting = JSON.stringify({ type: "starting", match_id: matchId, members: members.map((m) => member(m.att)) });
    for (const m of members) this.say(m.ws, starting);
  }

  /** Refuses with a fatal error, then closes; the others hear `member_left` if the socket had joined. */
  private async fatal(ws: WebSocket, att: Att, reason: string): Promise<void> {
    this.say(ws, errorFrame(reason, true));
    await this.leave(ws, att);
    this.shut(ws, reason);
  }

  private async leave(ws: WebSocket, att: Att): Promise<void> {
    if (att.gone) return;
    att.gone = true;
    try {
      ws.serializeAttachment(att);
    } catch {
      // A socket that already closed keeps no attachment; it is no longer listed either.
    }
    this.sent.delete(ws);
    if (att.joined && this.meta !== null) {
      const others = this.members().filter((m) => m.ws !== ws);
      const left = JSON.stringify({ type: "member_left", peer: att.peer });
      for (const m of others) this.say(m.ws, left);
      if (others.length === 0 && this.meta.nextId === 2 && this.meta.matchId === null) {
        // The creator left before anyone joined: nobody can use the room, so it goes at once.
        await this.remove();
      } else if (others.length === 0) {
        this.meta.emptiedMs = Date.now();
        await this.save();
      }
    }
    await this.schedule();
  }

  /** Counts a frame against the socket's 240 per rolling second; false drops it silently. */
  private withinRate(ws: WebSocket): boolean {
    const now = Date.now();
    const times = (this.sent.get(ws) ?? []).filter((t) => t + 1000 > now);
    if (times.length >= RELAY_FRAMES_PER_SEC) {
      this.sent.set(ws, times);
      return false;
    }
    times.push(now);
    this.sent.set(ws, times);
    return true;
  }

  private async schedule(): Promise<void> {
    const times = this.sockets()
      .filter((s) => !s.att.joined)
      .map((s) => s.att.openedMs + this.ms("HELLO_TIMEOUT_MS"));
    if (this.meta !== null) {
      times.push(this.meta.createdMs + this.ms("ROOM_LIFETIME_MS"));
      if (this.meta.emptiedMs !== null) times.push(this.meta.emptiedMs + this.ms("EMPTY_ROOM_MS"));
    }
    if (times.length > 0) await this.ctx.storage.setAlarm(Math.min(...times));
    else await this.ctx.storage.deleteAlarm();
  }

  /** Live sockets: accepted and not yet handled as closed. */
  private sockets(): Socket[] {
    return this.ctx
      .getWebSockets()
      .map((ws) => ({ ws, att: ws.deserializeAttachment() as Att | null }))
      .filter((s): s is Socket => s.att !== null && !s.att.gone);
  }

  /** Joined members in the order they joined (ids are assigned upward). */
  private members(): Socket[] {
    return this.sockets()
      .filter((s) => s.att.joined)
      .sort((a, b) => a.att.peer - b.att.peer);
  }

  /** Forgets the room and releases its place in RoomLimits. */
  private async remove(): Promise<void> {
    const code = this.meta?.code;
    this.meta = null;
    this.sent.clear();
    await this.ctx.storage.deleteAll();
    if (code !== undefined) await this.limits().release(code);
  }

  private limits() {
    return this.env.LIMITS.get(this.env.LIMITS.idFromName("global"));
  }

  private save(): Promise<void> {
    return this.meta === null ? Promise.resolve() : this.ctx.storage.put("meta", this.meta);
  }

  private ms(name: "HELLO_TIMEOUT_MS" | "EMPTY_ROOM_MS" | "ROOM_LIFETIME_MS"): number {
    return Number(this.env[name]);
  }

  private say(ws: WebSocket, frame: string | Uint8Array): void {
    try {
      ws.send(frame);
    } catch {
      // The socket closed first.
    }
  }

  private shut(ws: WebSocket, reason: string): void {
    try {
      ws.close(1000, reason);
    } catch {
      // Already closed.
    }
  }
}
