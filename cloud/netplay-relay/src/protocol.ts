// The frames of docs/netplay-protocol.md, checked exactly as the engine's netplay::lobby::frames checks them.

export const RELAY_PROTOCOL = 1;
export const MAX_TEXT_FRAME = 16 * 1024;
export const MAX_DATAGRAM = 1200;
export const MAX_RELAY_FRAME = 2 + MAX_DATAGRAM;
export const CODE_ALPHABET = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
export const CODE_LEN = 6;
export const CODE_TRIES = 8;
export const MAX_ROOM_SLOTS = 4;
export const MAX_NAME_CHARS = 24;
export const MAX_GAME_BYTES = 32;
export const RELAY_FRAMES_PER_SEC = 240;
/** Relay groups; member ids stop below the lowest. */
export const GROUP_MEMBERS = 0xffff;
export const GROUP_PLAYERS = 0xfffe;
export const GROUP_SPECTATORS = 0xfffd;

export type Member = { peer: number; name: string; slots: number; links: number };

export type Hello = {
  type: "hello";
  protocol: number;
  game: string;
  name: string;
  slots: number;
  max_slots: number;
  links: number;
};
export type Start = { type: "start"; match_id: string };
export type ClientFrame = Hello | Start;

/** A typed code as the protocol compares it, or null unless it is 6 characters of the alphabet. */
export function normalizeCode(typed: string): string | null {
  const code = [...typed]
    .filter((c) => c !== " " && c !== "-")
    .map((c) => (c >= "a" && c <= "z" ? c.toUpperCase() : c))
    .join("");
  return code.length === CODE_LEN && [...code].every((c) => CODE_ALPHABET.includes(c)) ? code : null;
}

/** A code drawn from the platform's randomness (rejection sampling keeps every character equally likely). */
export function randomCode(): string {
  let code = "";
  const byte = new Uint8Array(1);
  while (code.length < CODE_LEN) {
    crypto.getRandomValues(byte);
    const b = byte[0] ?? 255;
    if (b < 248) code += CODE_ALPHABET[b % 31];
  }
  return code;
}

const isInt = (v: unknown, max: number): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0 && v <= max;

/** A display name: 1 to 24 scalar values, none of general category Cc, and no lone surrogate (JSON text can carry one,
 * but the Rust clients reject its re-serialised escape and would drop out of the room). */
export function nameOk(name: string): boolean {
  if (!name.isWellFormed()) return false;
  const chars = [...name];
  return chars.length >= 1 && chars.length <= MAX_NAME_CHARS && !chars.some((c) => /\p{Cc}/u.test(c));
}

/** A match id as a canonical decimal string: 1 to 20 digits, no leading zero, at most 2^64 - 1. */
export function canonicalU64(text: unknown): text is string {
  if (typeof text !== "string" || !/^(0|[1-9][0-9]{0,19})$/.test(text)) return false;
  return BigInt(text) <= 0xffff_ffff_ffff_ffffn;
}

function exactKeys(frame: Record<string, unknown>, keys: string[]): boolean {
  const have = Object.keys(frame);
  return have.length === keys.length && keys.every((k) => have.includes(k));
}

/** Parses a client frame; null for anything the protocol calls `bad_frame`. */
export function parseClient(text: string): ClientFrame | null {
  if (new TextEncoder().encode(text).length > MAX_TEXT_FRAME) return null;
  let frame: unknown;
  try {
    frame = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof frame !== "object" || frame === null || Array.isArray(frame)) return null;
  const f = frame as Record<string, unknown>;
  if (f.type === "hello") {
    const keys = ["type", "protocol", "game", "name", "slots", "max_slots", "links"];
    const typed = isInt(f.protocol, 0xffff) && typeof f.game === "string" && typeof f.name === "string"
      && isInt(f.slots, 255) && isInt(f.max_slots, 255) && isInt(f.links, 255);
    return exactKeys(f, keys) && typed ? (f as Hello) : null;
  }
  if (f.type === "start") {
    return exactKeys(f, ["type", "match_id"]) && canonicalU64(f.match_id) ? (f as Start) : null;
  }
  return null;
}

/** Why a hello is refused, or null when it is in range. */
export function checkHello(h: Hello): string | null {
  if (h.protocol !== RELAY_PROTOCOL) return "protocol";
  if (h.slots === 0) return "spectators_unsupported";
  const gameOk = h.game.length >= 1 && h.game.length <= MAX_GAME_BYTES && /^[a-z0-9_-]+$/.test(h.game);
  if (!gameOk || !nameOk(h.name) || h.slots > h.max_slots || h.max_slots > MAX_ROOM_SLOTS) return "bad_hello";
  return null;
}

/** Splits a client's relay frame into its destination and datagram; null outside 3 to 1202 bytes. */
export function decodeRelay(frame: Uint8Array): { dest: number; datagram: Uint8Array } | null {
  if (frame.length < 3 || frame.length > MAX_RELAY_FRAME) return null;
  return { dest: (frame[0] ?? 0) | ((frame[1] ?? 0) << 8), datagram: frame.subarray(2) };
}

/** A relay frame as the server delivers it: the sender, little-endian, then the datagram. */
export function encodeRelay(sender: number, datagram: Uint8Array): Uint8Array {
  const out = new Uint8Array(2 + datagram.length);
  out[0] = sender & 0xff;
  out[1] = sender >> 8;
  out.set(datagram, 2);
  return out;
}

export const errorFrame = (reason: string, fatal: boolean) => JSON.stringify({ type: "error", reason, fatal });
