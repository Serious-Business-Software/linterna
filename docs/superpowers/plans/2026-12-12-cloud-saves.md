# Saves phase 2: cloud saves, provider-agnostic

Revises phase 2 of `2026-12-12-saves.md` after an owner change: the engine must not be tied to any provider. Phase 1 (local saves, SV-1 to SV-7) is unchanged. Revision 3 of this phase, approved after three adversarial reviews (verify every save that moves, no store lock across network calls, safe without conditional writes, tombstone deletes, an honest folder backend, HTTP credentials, the conformance API, what sync compares, adapter notes, step sizes).

## Shape

- **Core crate `cloud_saves`** (new member, depends only on `game`, `serde`, `serde_json`, `thiserror`): the `CloudBackend` trait, the sync engine and conflict rule, an in-memory backend, a local-folder backend, and a conformance suite any backend runs. No network code, no provider code.
- **Adapters are their own crates**, each optional: `cloud_http` (a generic HTTP backend speaking a small documented REST protocol, over `ureq`) first; iCloud, Firebase or Google Cloud Storage, and Steam Cloud deferred with mapping notes below. A game that uses one never compiles another.
- **Facade features**: `cloud` re-exports `cloud_saves` as `linterna::saves::cloud`; `cloud-http` adds the HTTP adapter. `cloud` is on by default (no network code; the gate tests default features), `cloud-http` is off by default.
- **Reference server**: the private repo `Serious-Business-Software/linterna-cloud` (Hono, D1, R2, vitest in workerd with local D1 and R2) implements the REST protocol. It is one server among any that speak the protocol. Not deployed; no Cloudflare resources are created.

## The backend trait

```rust
pub trait CloudBackend: Send {
    /// Identifies the account and place (such as "http:https://saves.example.com/player/abc" or "folder:/path"),
    /// so a sync record made against one backend is never applied to another.
    fn id(&self) -> String;
    fn capabilities(&self) -> Capabilities;
    fn list(&mut self, game: &str) -> Result<Vec<RemoteSlot>, CloudError>;
    fn download(&mut self, game: &str, slot: &str) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError>;
    /// Writes only if the slot is in the state `expect` names; otherwise `Conflict`.
    fn upload(&mut self, game: &str, slot: &str, bytes: &[u8], meta: &SlotMeta, expect: &Expect)
        -> Result<RemoteSlot, CloudError>;
    /// Removes a tombstone for cleanup, only if the slot is still at `expect`; sync deletes saves with tombstones.
    fn remove(&mut self, game: &str, slot: &str, expect: &Version) -> Result<(), CloudError>;
}
pub struct Capabilities { pub conditional_writes: bool, pub max_bytes: Option<u64>, pub max_slots: Option<u32> }
pub struct Version(pub String);            // opaque, never reused for another write of the same slot
pub enum Expect { Absent, Version(Version) }
pub struct SlotMeta { pub content_hash: String, pub saved_at_ms: u64, pub tick: u32, pub size: u64 }
pub struct RemoteSlot { pub slot: String, pub version: Version, pub meta: SlotMeta }
pub enum CloudError { Conflict { current: Option<RemoteSlot> }, Unauthorized, TooLarge { max: u64 }, SlotLimit,
                      Unavailable(String) /* retry later: offline, rate limited, 5xx */, Other(String) }
```

- Blocking calls: the sync runs on the window's writer thread, never the frame thread; an adapter over an async SDK blocks inside itself. Auth, sign-in and device linking are the adapter's business (an HTTP token, the player's Apple ID, the Steam user), not the trait's.
- `content_hash` is the engine's checksum of the exact save bytes (the checksum that ends every save), so equality needs no extra crate and no server-side hashing. **Sync decides everything by content hash; versions are used only to make a write conditional.** A backend that reused a version would at worst let one stale write through, never make a changed save look unchanged.
- **Every save that moves is verified.** A downloaded blob must be a valid save (`SaveFile::from_json`, its own checksum, naming this game) or a valid tombstone, and match the content hash in the `RemoteSlot` that `download` returned (not the listing's: if the slot changed since the listing, the rule runs again for that slot with the newer remote) before it can replace anything; otherwise the local slot stays and the report names the damaged remote. A local file that fails `from_json` is never uploaded.
- **Deletes are tombstones** (and the conformance suite's delete cases are tombstone uploads and conditional `remove`). Sync deletes a slot by conditionally uploading a tiny tombstone document (`{"format":"linterna-tombstone",...}` with its own checksum) in place of the save, so delete versus change is safe wherever uploads are conditional (CloudKit's conditional save policy, for one, covers saves but not deletes). `SlotMeta` gains `tombstone: bool`, so a backend can leave tombstones out of its slot cap (the HTTP protocol sends `X-Tombstone: 1`). `remove(game, slot, expect)` takes the tombstone's own version and is only for cleanup of tombstones older than a set age (and when `SlotLimit` comes back); it never removes a live save.
- Conditional writes are the one thing sync needs from a backend for safety. A backend without them (Steam Cloud, iCloud key-value and document storage, a folder shared by a file-sync tool) reports `conditional_writes: false`. Then nothing is ever replaced silently: whenever sync overwrites a local save with a remote one, the local copy is first kept as a conflict copy (so a remote upload that clobbered another device's save can be recovered on that device); on such backends only the newest 3 copies per slot are kept (copies whose content matches a save still held locally or remotely are dropped first), as the guide says. Tested in SV-9b.

## Sync engine (in the core)

The per-slot rule from revision 3, with version tokens in place of revisions:

- The sync record is a local reserved slot `linterna-cloud` holding, per backend id, per slot, the last synced version and content hash. Never uploaded, never listed.
- L local content hash, R remote, B record: L = R, whatever B says: record it (heals a crash between a transfer and the record write). L = B and R = B: nothing. L changed only: upload with `Expect::Version(B)` (or `Absent`). R changed only: download and replace the local slot only if it still holds what sync read (compare and replace under the store lock). Both changed, a `Conflict`, or no record and different content: the later `saved_at_ms` wins (ties: larger content hash) and keeps the slot on both sides; the loser is kept locally as `linterna-conflict-<slot>-<saved_at_ms>-<hash8>` (never replaced, never uploaded, listed by `Saves::conflicts()`, restorable, deletable). Deletes follow the same rule; delete versus change: the change wins.
- `Unavailable` stops the run and keeps everything for the next one; offline play is unaffected.
- **One sync at a time.** The window and a game share one `SharedStore<S>` (`Arc<Mutex<S>>` plus a sync lock); `CloudSync::sync(&SharedStore<S>, &mut backend)` holds the sync lock for its whole run, so two syncs never interleave their updates to the `linterna-cloud` record (a second caller waits or gets `SyncBusy` with `try_sync`).
- **No store lock across network calls.** Sync takes the local store's lock only for each local read and each compare-and-replace, never while the backend works, so a load (which waits only for queued local writes) is never held up by the network.
- `CloudSync::sync(&shared, &mut backend) -> SyncReport` (what moved, conflicts kept, damaged remotes, errors), so a game can run it itself; the window runs it on start and after saves on its writer thread (`Play::cloud(backend)`), debounced (at most one sync per 30 seconds unless the game asks) with back-off after `Unavailable`, and reports conflicts and failures in the toast.
- Switching accounts (another backend `id`) starts a fresh record: local slots upload, and slots on both sides with different content become conflict copies, as documented.

## Backends shipped

- `MemoryBackend`: a shared in-memory store with conditional writes; two handles to one store act as two devices. For tests and examples.
- `FolderBackend`: a folder on this machine or a network share, one `<game>/<slot>.<version>.json` file per stored version, where the version is a fresh random token and the metadata sits inside the file (so blob and metadata are one atomic write); the current version is named by a small `<slot>.current` pointer replaced by rename. Conditional writes take an exclusive lock file, judged stale by its modification time as the file system records it (not an embedded clock) once older than 30 seconds, so a crashed writer cannot block writes forever; each locked write takes well under a second. It reports `conditional_writes: true` only for a local or network folder; a folder synced by a tool such as Dropbox or Syncthing must be opened with `FolderBackend::synced(path)`, which reports `false`, because a lock file means nothing across such tools. For tests, examples and local setups.
- `cloud_http::HttpBackend`: the REST protocol below over `ureq` (approved in its own step, with `cargo deny` across its tree and the TLS choice settled there). The game calls `HttpBackend::register(url, &store)` (first device), `backend.link_code()` (shows a code on a signed-in device) and `HttpBackend::join(url, code, &store)` (another device), since the engine has no UI of its own. The device token is kept in the reserved local slot `linterna-cloud-auth` (Keychain storage on Apple platforms is a follow-up through `ios_native`), and `id()` never contains a secret: it is the server URL and the player id. The token sits in each game's own store, so a player links each game separately (said in the guide). `capabilities()` reads the server's limits from `GET /v1/limits`.

## Conformance suite

`cloud_saves::conformance::check(make: impl FnMut(&str) -> (B, B), cleanup: impl FnMut(&str)) -> Result<(), String>`: for each case it calls `make` with a fresh unique game name and gets two handles on the same store (two devices), then `cleanup` with that name, so one suite runs on in-memory stores and on live services alike (a public function, so any adapter crate's own test calls it; for adapters that need a live service, a test the owner runs by hand). Cases: create when absent; `Absent` against an existing slot is `Conflict`; a stale version is `Conflict` with the current slot; download returns the exact bytes and metadata; list matches; a tombstone upload is conditional like any upload and `remove` refuses a stale version or a live save; tombstones do not count toward a declared slot limit; a version token is never reused, including after a tombstone and a re-create (reported, not required, since sync compares content); two handles racing the same `Expect` give one winner (skipped, and reported as skipped, when `conditional_writes` is false) whose bytes are what a download returns; size and slot limits, when declared, are reported as `TooLarge` and `SlotLimit`; game namespaces do not mix.

## HTTP protocol (documented in `docs/cloud-protocol.md`)

Bearer-token auth; `GET /v1/limits`; `POST /v1/players` (first device), `POST /v1/link-codes` and `POST /v1/devices` (link another device), `DELETE /v1/devices/:id`; `GET /v1/games/:game/saves`; `GET`, `PUT` (`If-None-Match: *` or `If-Match: "<version>"`, headers `X-Saved-At`, `X-Tick`, `X-Content-Hash`) and `DELETE` (`If-Match` on a tombstone's version; refused for a live save) on `/v1/games/:game/saves/:slot`; a `PUT` with `X-Tombstone: 1` stores a tombstone that the slot cap does not count; `409` with the current slot on a failed condition; `413` and `409 slot_limit`; JSON errors. Versions are opaque strings. The Worker follows revision 3's server design: a fresh random R2 key per blob, D1 updated by one conditional statement, tombstones so versions never repeat, hashed device tokens and link codes, rate limiting by IP, `gitleaks` before the first push.

## Steps

| Step | What | Gate flags expected |
|---|---|---|
| SV-8a | `cloud_saves`: trait, errors, `MemoryBackend` | `--allow-new-member cloud_saves` |
| SV-8b | The conformance suite, run against `MemoryBackend` | none |
| SV-9a | Sync record and the per-slot rule with verification and tombstones; two-device, race, crash-between-transfer-and-record, damaged-remote, delete and offline tests on `MemoryBackend` | none |
| SV-9b | Conflict copies (including the no-conditional-writes case) and `Saves::conflicts`, `restore_conflict`, `delete_conflict` in `game` | none |
| SV-10 | `FolderBackend`, passing the conformance suite | none |
| SV-11 | Facade feature `cloud`, `Play::cloud(backend)` syncing on the writer thread, GUIDE section | `--allow-protected-edits crates/linterna/Cargo.toml` (and `crates/runtime/Cargo.toml` if runtime gains the optional dependency) |
| SV-12 | Approve `ureq` (and any `deny.toml` license change) | none |
| SV-13 | `cloud_http`: `HttpBackend`, the protocol doc, a fake protocol server on `std::net::TcpListener` in its tests running the conformance suite; facade feature `cloud-http` | `--allow-new-member cloud_http`, `--allow-protected-edits crates/linterna/Cargo.toml` |
| (repo) | `linterna-cloud` Worker implementing the protocol, vitest in workerd | not gated here |

## Deferred adapters

Each says whether it can pass the conformance suite's "a version is never reused" case; sync does not depend on it (it compares content), but the suite reports it.

- **iCloud (CloudKit)**: one record per slot in the private database, the save as a `CKAsset`; the record change tag is the version and the `ifServerRecordUnchanged` save policy gives conditional uploads (tombstones cover deletes). Change tags are not reused. Its cleanup `remove` can only check the version, then delete (CloudKit deletes are unconditional), so a slot re-created in between could be removed; cleanup therefore runs only on tombstones older than a day. Native calls go through `crates/ios_native` (the one crate allowed `unsafe`), macOS too; the adapter keeps only `Send` handles and talks to the framework objects on their own queue. Needs a signed app with the iCloud entitlement, so `cargo run` builds cannot use it. Sign-in is the device's Apple ID, so there is no linking.
- **iCloud document storage** (the ubiquity container): files the system syncs. No conditional writes (`false`); the system's own conflicts appear as `NSFileVersion` copies, which the adapter turns into conflict copies; a slot can be listed before its file has downloaded, so `download` starts the download and returns `Unavailable`. Versions come from file modification dates plus content hash (reuse not possible in practice).
- **iCloud key-value storage**: 1 MB in all and per key, no conditional writes (`false`), last writer wins; only for very small saves.
- **Firebase**: the Firebase Storage REST API with the user's Firebase ID token (the Google Cloud Storage JSON API expects Google OAuth credentials instead; to be verified when the adapter is built), object generation as the version and a generation precondition for conditional uploads; or Firestore documents with transactions for small saves. Generations are not reused. A server-side adapter could use GCS directly with a service account.
- **Steam Cloud** (`ISteamRemoteStorage`, through a Steamworks binding): files per slot written to a local copy that Steam syncs at launch and exit, so `list` shows that local view, not the server; no conditional writes (`false`), a small manifest file for metadata, and Steam's own conflict dialog may also appear.
- **Web**: the HTTP adapter needs a `fetch` transport in the web player (async), so web cloud sync waits for it.
