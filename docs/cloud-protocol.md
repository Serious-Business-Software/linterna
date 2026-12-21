# Linterna cloud saves: the HTTP protocol

A server that speaks this protocol stores players' save slots for `cloud_http::HttpBackend`. Any server can: the reference one is a Cloudflare Worker in the private `linterna-cloud` repository. The engine owns every decision (what to upload, conflicts, deletes); the server only stores bytes and enforces conditions and limits.

## Basics

- Every address is under a base URL such as `https://saves.example.com`. Clients refuse plain `http://` except to the same machine, follow no redirects, and ignore proxy environment variables.
- Authenticated requests carry `Authorization: Bearer <token>`. A missing, wrong or revoked token is `401`.
- Errors are JSON, `{"error": "<code>", ...}`, with the status codes below. Clients treat `408`, `429` and every `5xx` as "unavailable, try later", so a server may answer those whenever it is busy or rate limiting.
- Names: `:game` and `:slot` are 1 to 64 characters of `[A-Za-z0-9_-]`. A server answers `400` to any other.
- Versions are opaque strings chosen by the server, sent as quoted entity tags (`ETag: "<version>"`). A version is never reused for another write of the same slot, even after the slot is deleted and made again, and never contains `"`.

## Players and devices

| Request | Auth | Answer |
|---|---|---|
| `POST /v1/players` with `{}` | none | `200 {"player", "device", "token"}`: a new player with this as its first device |
| `POST /v1/link-codes` with `{}` | yes | `200 {"code", "expires_at_ms"}`: a short code that links one more device to the player |
| `POST /v1/devices` with `{"code"}` | none | `200 {"player", "device", "token"}`; `401 {"error":"bad_code"}` for a wrong, used or expired code |
| `DELETE /v1/devices/:device` | yes | `204`: the device's token stops working (a device may revoke itself or another of the same player) |

A code works once and briefly (the reference server: 10 minutes), is short enough to type, and is checked without regard to case, spaces or dashes. Servers MUST generate link codes from a CSPRNG with at least 30 bits of entropy, in at least 6 ASCII alphanumeric characters that do not depend on case: for example 6 characters of a 32-symbol alphabet such as Crockford base-32, or more characters of a smaller one (the reference server: 8 of 31). They store tokens and codes hashed, and rate-limit the two unauthenticated requests by address. Clients refuse server link codes with fewer than 6 alphanumeric characters, all-identical characters (case-insensitive), invalid characters (anything other than ASCII alphanumeric, spaces or dashes), or a zero expiry timestamp. A device has one live code at a time (a new one replaces it), and revoking a device cancels its codes.

## Limits

`GET /v1/limits` (auth) answers `200 {"max_bytes": <n or null>, "max_slots": <n or null>}`: the largest save it stores and the most live slots per game. Tombstones do not count toward `max_slots`.

## Saves

A slot's metadata, as JSON (in listings and in answers to `PUT`):

```json
{"slot": "quick", "version": "v7", "content_hash": "0f3a...", "saved_at_ms": 1765000000000, "tick": 3600, "size": 2048, "tombstone": false}
```

| Request | Answer |
|---|---|
| `GET /v1/games/:game/saves` | `200 {"saves": [<metadata>...]}`, tombstones included, in any order |
| `GET /v1/games/:game/saves/:slot` | `200` with the exact stored bytes and the headers `ETag`, `X-Content-Hash`, `X-Saved-At`, `X-Tick`, `X-Tombstone` (`0` or `1`); `404` if nothing is stored |
| `PUT /v1/games/:game/saves/:slot` | stores the body as the slot's new version; `200 <metadata>` |
| `DELETE /v1/games/:game/saves/:slot` | removes a tombstone; `204` |

A `PUT` carries the save as its body and `X-Content-Hash`, `X-Saved-At`, `X-Tick` and `X-Tombstone`, which the server stores beside it and returns unchanged. It must carry exactly one condition:

- `If-None-Match: *`: only if nothing is stored, not even a tombstone.
- `If-Match: "<version>"`: only if the slot holds that version.

Other answers to a `PUT`:

- `409 {"error":"conflict","current": <metadata or null>}` when the condition fails, with what the slot holds now.
- `409 {"error":"slot_limit"}` when a live save would take a new slot past `max_slots` (replacing a live save never does), or when a new slot of any kind would pass a storage limit of the server's own, such as on stored slots per game counting tombstones or on games per player. Turning a live save into a tombstone never does.
- `400 {"error":"bad_tombstone"}` when a tombstone is over 1 KiB (the engine's are a few hundred bytes).
- `413 {"error":"too_large","max_bytes": <n>}` when the body is over `max_bytes`.
- `428 {"error":"precondition_required"}` without a condition.

A `DELETE` must carry `If-Match: "<version>"` and only removes a tombstone: `409 {"error":"conflict","current": ...}` if the slot holds another version, `409 {"error":"live_save"}` if it holds a save, `404` if it holds nothing. Clients delete a save by uploading a tombstone over it; `DELETE` is only for cleaning up old tombstones.

A server checks each condition and writes in one atomic step, so of two racing writes with the same condition exactly one succeeds. The reference server stores each version's bytes under a fresh random key and moves the slot's row to it with one conditional statement.

## Checking a server

`cloud_saves::conformance::check` runs the cases every backend must pass. Pointed at a test account on a server through `HttpBackend::connect`, it checks that server.
