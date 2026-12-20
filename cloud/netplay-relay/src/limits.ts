// RoomLimits: one Durable Object (named "global") that counts live rooms, in all and per creator address, so one
// address cannot fill the relay with rooms. A room reserves its place when its creator's hello arrives and releases
// it when the room goes. A reservation older than a room's lifetime is dropped, so a room that never released (an
// object that was reset) cannot hold a place for ever. Counts live in memory: if this object is evicted they start
// again from zero, which only lets a few more rooms in.

import { DurableObject } from "cloudflare:workers";
import type { Env } from "./index";

/** Live rooms the whole relay holds; a create past this gets `busy`. */
export const MAX_ROOMS = 4096;
/** Live rooms one address may have made; a create past this gets `busy`. */
export const MAX_ROOMS_PER_ADDRESS = 8;

type Reservation = { ip: string; atMs: number };

export class RoomLimits extends DurableObject<Env> {
  private rooms = new Map<string, Reservation>();

  /** Reserves a place for room `code` made from `ip`; false when the relay or that address is full. */
  reserve(code: string, ip: string): boolean {
    const now = Date.now();
    const lifetime = Number(this.env.ROOM_LIFETIME_MS);
    for (const [c, r] of this.rooms) if (now >= r.atMs + lifetime) this.rooms.delete(c);
    if (this.rooms.has(code)) return true;
    const mine = [...this.rooms.values()].filter((r) => r.ip === ip).length;
    if (this.rooms.size >= MAX_ROOMS || mine >= MAX_ROOMS_PER_ADDRESS) return false;
    this.rooms.set(code, { ip, atMs: now });
    return true;
  }

  /** Room `code` is gone. */
  release(code: string): void {
    this.rooms.delete(code);
  }
}
