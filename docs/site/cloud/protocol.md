---
title: "Cloud saves: the HTTP protocol"
weight: 10
description: "The HTTP protocol between the engine's cloud save client (cloud_http::HttpBackend) and a server that stores players' save slots: endpoints, headers, fields, status codes, limits and the client's known gaps."
engine_version: "%%ENGINE_VERSION%%"
---

This page describes the HTTP protocol that `cloud_http::HttpBackend` (the engine's cloud save client) speaks, so you can build or check a server for it. The engine owns every decision (what to upload, conflicts, deletes); the server only stores bytes and enforces conditions and limits. For how a game turns cloud saves on, see [Saves](../build/saves.md#cloud-saves).

A server for this protocol is not part of the engine. The engine repository at this version holds only the client (`crates/cloud_http`), the sync rules (`crates/cloud_saves`) and a small in-memory test server (`crates/cloud_http/tests/support/mod.rs`) that the client's tests run against. The documentation names a reference server (a Cloudflare Worker in a private repository). Its source is not in the engine repository, so nothing it does beyond what the client and the test server show could be checked for these pages. Where this page says what a server must do, that is the protocol's contract: the client relies on it, and `cloud_saves::conformance::check` tests the parts marked below.

## Basics

- Every address is under a base URL such as `https://saves.example.com`. The client refuses plain `http://` except to this machine (`127.0.0.1`, `localhost` or `[::1]`, with no `user@` part), and it follows no redirects: any `3xx` answer is a failure. A trailing `/` on the base URL is ignored.
- A request that takes longer than 30 seconds counts as the cloud being unavailable. The client reads at most 64 MiB of any response body.
- Authenticated requests carry `Authorization: Bearer <token>`. The client treats both `401` and `403` as "not signed in" and asks the player to sign in again.
- Errors are JSON, `{"error": "<code>", ...}`, with the status codes below. The client treats `408`, `429` and every `5xx` as "unavailable, try later" (play goes on offline and sync tries again later), so a server may answer those whenever it is busy or rate limiting. Any other unexpected status is a failure of that one slot, and sync carries on with the others. The client reads the `error` code of a `409` to tell `conflict` from `slot_limit`, so a `409` whose body is not JSON of the shapes below counts as a plain failure. A `413` is a too-large save whatever its body, but the limit it reports comes from `max_bytes` in the body (0 if absent).
- Names: `:game`, `:slot` and `:device` are 1 to 64 characters of `[A-Za-z0-9_-]`. The client only checks that a name is not empty and uses only those characters, and refuses to send a request otherwise. A server should answer `400` to any other name or a length over 64. (The engine's own slot names are narrower: 1 to 40 lowercase letters, digits, `_` and `-`.)
- Versions are opaque strings chosen by the server, sent as quoted entity tags (`ETag: "<version>"`). The client strips the quotes it reads and sends them back quoted, so a version must never contain `"`. A version is never reused for another write of the same slot, even after the slot is deleted and made again (the conformance suite only reports a reused version, it does not fail it).

## Players and devices

| Request | Auth | Answer |
|---|---|---|
| `POST /v1/players` with `{}` | none | `200 {"player", "device", "token"}`: a new player with this as its first device |
| `POST /v1/link-codes` with `{}` | yes | `200 {"code", "expires_at_ms"}`: a short code that links one more device to the player |
| `POST /v1/devices` with `{"code"}` | none | `200 {"player", "device", "token"}`; `401 {"error":"bad_code"}` for a wrong, used or expired code |
| `DELETE /v1/devices/:device` | yes | `204`: the device's token stops working (the client only ever revokes its own device, when the player signs out) |

The two unauthenticated requests are sent as `application/json`. The client sends the link-code request with the body `{}` and no `Content-Type`. `expires_at_ms` is milliseconds since the Unix epoch. The client trims spaces around a code the player typed and sends it otherwise as it is, so a server should compare codes without regard to case, spaces or dashes.

A code should work once and briefly and be short enough to type. A device should have one live code at a time (a new one replaces it), revoking a device should cancel its codes, tokens and codes should be stored hashed, and the two unauthenticated requests should be rate limited by address. The engine cannot check any of that. A code must have at least 30 bits of entropy and 6 ASCII letters or digits. The client refuses a shorter code and one that repeats a single character. The protocol sets no minimum for token length or token lifetime, so a server author must choose those: an unauthenticated `POST /v1/devices` is the only barrier between a guesser and a player's saves.

## Limits

`GET /v1/limits` (auth) answers `200 {"max_bytes": <n or null>, "max_slots": <n or null>}`: the largest save it stores and the most live slots per game. Tombstones do not count toward `max_slots`. A client signed in through `HttpBackend::connect`, `register` or `join` reads this at once. One started with `HttpBackend::signed_in` reads it with its first listing. The client does not check a save against these limits before sending it, so the server's `413` and `409` answers are what stop an oversized or surplus save.

## Saves

A slot's metadata, as JSON (in listings and in answers to `PUT`). All seven fields are required, and the client fails the request if one is missing:

```json
{"slot": "quick", "version": "v7", "content_hash": "0f3a1c52b9d84e67", "saved_at_ms": 1765000000000, "tick": 3600, "size": 2048, "tombstone": false}
```

`content_hash` is the 16 hex digits that end every engine save document (and every tombstone). The server stores it and returns it unchanged.

| Request | Answer |
|---|---|
| `GET /v1/games/:game/saves` | `200 {"saves": [<metadata>...]}`, tombstones included, in any order |
| `GET /v1/games/:game/saves/:slot` | `200` with the exact stored bytes and the headers `ETag`, `X-Content-Hash`, `X-Saved-At`, `X-Tick`, `X-Tombstone` (`0` or `1`); `404` if nothing is stored |
| `PUT /v1/games/:game/saves/:slot` | stores the body as the slot's new version; `200 <metadata>` |
| `DELETE /v1/games/:game/saves/:slot` | removes a tombstone; `204` |

On a `GET` of a slot the client needs `ETag`, `X-Content-Hash`, `X-Saved-At` and `X-Tick`, and takes the size from the body. A missing `X-Tombstone` counts as a live save. A `404` from the listing or the limits request is read as "this server does not speak the protocol".

A `PUT` carries the save as its body (`Content-Type: application/octet-stream`) and `X-Content-Hash`, `X-Saved-At`, `X-Tick` and `X-Tombstone`, which the server stores beside it and returns unchanged. It must carry exactly one condition:

- `If-None-Match: *`: only if nothing is stored, not even a tombstone.
- `If-Match: "<version>"`: only if the slot holds that version.

Other answers to a `PUT`:

- `409 {"error":"conflict","current": <metadata or null>}` when the condition fails, with what the slot holds now.
- `409 {"error":"slot_limit"}` when a live save would take a new slot past `max_slots` (replacing a live save never does). A server may also use this when a new slot of any kind would pass a storage limit of its own, such as stored slots per game counting tombstones, or games per player. Turning a live save into a tombstone never does.
- `400 {"error":"bad_tombstone"}` when a tombstone is over 1 KiB (the engine's are a few hundred bytes).
- `413 {"error":"too_large","max_bytes": <n>}` when the body is over `max_bytes`.
- `428 {"error":"precondition_required"}` without a condition.

A `DELETE` must carry `If-Match: "<version>"` and only removes a tombstone: `409 {"error":"conflict","current": ...}` if the slot holds another version, `409 {"error":"live_save"}` if it holds a save, `404` if it holds nothing. The client reads a `404` here as a conflict with nothing there. Clients delete a save by uploading a tombstone over it; `DELETE` is only for cleaning up old tombstones.

A server must check each condition and write in one atomic step, so that of two racing writes with the same condition exactly one succeeds. The conformance suite runs such a race.

## What the client checks

The conformance suite in `cloud_saves::conformance::check` covers: creating only when absent, conditional uploads and `409 conflict` with `current`, exact bytes round trips, listings, tombstone upload and removal (a live save is never removed by `DELETE`), two devices racing on one version, `max_bytes` and `max_slots` answers, and one game's slots never reaching another. Pointed at a test account on a server through `HttpBackend::connect`, it checks that server. The in-memory test server in `crates/cloud_http/tests/support/mod.rs` passes it. It does not implement `400` for bad names, `bad_tombstone` or any rate limit, so those parts of the contract are not exercised by the engine's tests.

Whatever a server stores, the client checks it before using it: a download must be a sound save of this game (or a tombstone of this game) whose checksum equals the `X-Content-Hash` the server recorded, or it is reported as a damaged cloud copy and never replaces a local save. The checksum is a 64-bit non-cryptographic hash. It detects damage, not tampering: a server, or anyone holding a device's token, can store any save with a matching hash. A game should treat saves that come from the cloud as untrusted input.

## Known gaps in the client

These are what the client does at this version. Each is something to design around, not a promise.

- The device token is stored as plain text in the local reserved save slot `linterna-cloud-auth` (the file `saves/slots/linterna-cloud-auth.json` in the game's data folder), written with the process's default file permissions. It is never uploaded. A copy of the saves folder (a backup, or a support request) includes it.
- Signing in is two requests: the server makes the player or device, then the client reads `GET /v1/limits`, and only then writes the credentials. If the second request or the write fails, the client asks the server once to revoke the new device and returns the error. The one-time code is spent, so the player needs a fresh one.
- `sign_out` forgets the credentials on this device first and then asks the server to revoke the token. Offline, the second step fails and the token stays valid on the server, with nothing left on the device to retry the revoke.
- The client connects directly and ignores proxy environment variables.
- A failure to read a response body counts as "unavailable", which ends the whole sync run. A body over 64 MiB is instead a too-large error for that slot alone, and sync goes on with the others. A server should still enforce `max_bytes`.
- A tombstone from the cloud deletes the local save after keeping it as a conflict copy. The client checks that a tombstone names this game, not that it names the same slot.
- At most three conflict copies are kept per slot: the one just made and the newest others.
- A conflict is decided by the saves' own save times (the saving device's clock), then their hashes, so a device with a far-future clock wins every conflict.
- Server-chosen error text can end up in a toast (as "Sync stopped: ..."), at any length.
- Requests carry no signature, nonce or timestamp, and the protocol sets no token expiry. A captured request can be replayed until the device is revoked (a replayed `PUT` fails with `409` once the slot has moved on). Protection rests on HTTPS.

## Checking a server

`cloud_saves::conformance::check` runs the cases every backend must pass. It is a Rust function that you call from a test, with a closure that returns two connected clients of the same account on a fresh game name each time, and a cleanup closure.
