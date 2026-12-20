# Linterna mods and runtime content contract (MD)

## Purpose and scope

Let players and creators add content to a shipped Linterna game without recompiling it, and let games load large or optional assets at runtime instead of embedding them. Two pieces:

1. **Content packs**: a versioned, hashed pack format (a folder or a single `.lpak` file) holding images, sounds, Aseprite and skeleton data, tile maps, configs, locale tables, shaders and any other data, loaded at runtime from disk (desktop, iOS and Android app storage) or fetched (web). It covers DLC, user levels, texture and sound replacement, and large or optional asset sets loaded at runtime instead of embedded. In this contract a pack is read whole into memory; reading `.lpak` files lazily, file by file, is a later step (lane R), which the format already allows because a pack's hash depends only on its file table (rule 6).
2. **Gameplay mods**: user logic without recompiling, as sandboxed WebAssembly modules run by a pure-Rust interpreter with integer-only code, fuel limits and a narrow host API that each game shapes for itself.

Everything that can change play is part of the session's identity, like its config, seed and launch context: a run with packs and mods replays exactly, and a replay or save made with content refuses to load without exactly that content.

The contract covers the pack format and its versioning, the mod runtime choice with the alternatives weighed, the host API, the determinism, replay and save model, the per-platform plan, the security model, failure behavior, the steps of the core and the lanes that follow it, and numbered conformance tests.

Outside this contract: a mod store or download service (the engine loads bytes; where they come from is the game's or a provider adapter's business, as with cloud saves); signed packs and publisher keys (decision 9); mods that draw or play sound directly (mods change state through the game's commands; drawing follows from state); changing content inside a running session (another content set is another session, rule 14); netplay with content until lane N (rule 27); editing packs in the engine (agents and ordinary tools write folders, `linterna pack build` packs them).

## Current path (checked 2026-12-20 on `develop` 0cd71353)

- Assets are embedded at build time. `cargo xtask assets <game>` packs every image of a game into atlas pages and generates Rust that holds them as `&'static` data: `game::Atlas { pages: &'static [&'static [u8]], rects, sprites }` ([draw](../../../crates/game/src/draw.rs)) and `SpriteId { atlas: &'static Atlas, index: u16 }`. The renderer draws one atlas per frame, the atlas of the first sprite in the list; sprites from any other atlas are skipped ([frame](../../../crates/render/src/frame.rs) `atlas: Option<&'static Atlas>`). Audio configs name embedded sounds. In debug builds `Play::asset_dir` reloads changed files, a development aid only.
- A session's identity is its config JSON, its seed and an optional `LaunchContext` (E4). `Session::build` ([session](../../../crates/game/src/session.rs)) calls `G::init_launched` or `G::init`; `step_with` makes `TickCtx::new(seed, tick)` ([ctx](../../../crates/game/src/ctx.rs)) for each tick; `seek_with` re-runs ticks from a snapshot the same way. `TickCtx::at_seed_tick` builds an inner context for `Shell`, whose `init` and `start_new_run` ([shell](../../../crates/game/src/shell.rs)) call `G::init`, and whose replay-based `SaveSlot` ([shell save](../../../crates/game/src/shell/save.rs), `deny_unknown_fields`) reloads through `Session::from_json`. The windowed runner and the web player play games as `Session<Shell<G>>`. Outside `game`, `netplay::timeline` constructs a `TickCtx`.
- Sessions are rebuilt from recorded configs by `Session::from_replay` (replay `verify`, `game::query`, `game::repro`, `runtime::clip`, `app` and `web` verify, `agent` `load`), `Session::from_json_launched` (`game::moment::open`), `SaveFile::into_session` through `Session::resume_launched` (which builds a session with `from_json` to check the config), `Session::unrecorded` (the goals runner) and the agent registry's `from_json`.
- `GameReplay` ([replay](../../../crates/game/src/replay.rs)) is version 1 without a launch context and version 2 with one; `supported_version` refuses anything else with `SessionError::Version`.
- Saves (`SaveFile` in [save](../../../crates/game/src/save.rs)) are format version 2 with an optional `launch`; `SaveError` names every refusal (`NewerFormat`, `WrongGame`, `NewerState`, `Migration`, `Corrupt`, `Config`, `Refused`, ...). A save's checksum detects damage, not tampering.
- The agent registry ([registry](../../../crates/agent/src/registry.rs)) erases games behind `DynSession`; `schema` returns the config schema from `schemars`.
- Dependencies are limited to the gate's `APPROVED` list (`xtask/src/gate/checks/static_checks.rs`) plus the dev-only `proptest`. There is no hash function crate and no WebAssembly runtime approved. `sha2` 0.11.3 is already in `Cargo.lock` (through `rmcp`). `deny.toml` allows MIT, Apache-2.0, BSD, ISC, Zlib and Unicode-3.0 licenses.
- `unsafe_code = "forbid"` is a workspace lint; only `ios_native` and `android_native` may use `unsafe`. `FLOAT_FREE_CRATES` lists `fixed, sim, geom, physics, nav, world, netplay, skel, goals`.
- `wasmi` 2.0.6 (checked in its source): `Config::floats`, `consume_fuel`, `compilation_mode`, `allow_start_fn`, `set_max_recursion_depth`, `wasm_reference_types` and the other `wasm_*` switches, `enforced_limits` (whose `EnforcedLimits` offers only `default()`, no limits, and `strict()`), `StoreLimitsBuilder`, `Store::set_fuel` and `get_fuel`. Instantiation charges no fuel. Its `wat` feature parses text inside `Module::new` and never returns the binary. Its own crates `wasmi_core`, `wasmi_ir`, `wasmi_collections` and `wasmparser` 0.228 are caret dependencies, pinned only by `Cargo.lock`.

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `content` (new, `--allow-new-member content`, float-free) | Logical paths, `Limits`, the pack manifest (`pack.json`), `Pack`, the `.lpak` container (read and write), loading a pack folder, `PackHash` (SHA-256), `ContentSet` (ordered packs, overlay lookup, typed readers, a cache slot), `ContentManifest`, `ContentLibrary`, `compare`, `ContentError`, `Mismatch`, `MODS_RUNTIME`, the pack JSON schema | `sha2` (approved in MD-1); `serde`, `serde_json`, `schemars`, `thiserror`, `miniz_oxide` |
| `game` | `Session` content (`with_content`, `from_json_in`, `unrecorded_in`, `resume_in`, `from_replay_in`, `content`, `mod_logs`), `TickCtx::content` and its presentation log, `Game::init_content`, `Shell`'s content (rule 16a), `GameReplay.content` (replay version 3), `verify_in`, `SaveFile.content` (save format 3), `SaveSlot.content`, `SessionError::Content`, `SaveError::Content`, `Saves::load_in`, the moment-link refusal (rule 17a) | `content` |
| `mods` (new, `--allow-new-member mods`, float-free) | `ModApi`, the ABI 1 host functions, module scanning, validation and compilation, `ModHost` (lives in game state), `ModView`, `Outcome`, faults, `RUNTIME` | `wasmi` (approved in MD-1, pinned `=2.0.6`, default features off, `std` and `validate` on), `wasmparser` (approved in MD-1, pinned `=0.228.0`, the version `wasmi` uses, default features off, `std` on, for the scan of rule 21), `wat` as a dev-dependency (approved in MD-1, for tests written in the text format); `content`, `game`, `serde`, `serde_json`, `schemars`, `thiserror` |
| `linterna` | The `mods` feature (off by default, decision 6), `linterna::content`, `linterna::mods`, prelude entries | none |
| `samples` | Dodge's content hooks, the example pack `crates/samples/packs/dodge-tougher/` with its mod (`.wat` source and built `.wasm`) | `mods` through `linterna/mods`; `wat` as a dev-dependency |
| `xtask` | `wasmi`, `wasmparser`, `sha2` and `wat` in `APPROVED`; `content` and `mods` in `FLOAT_FREE_CRATES` (MD-1) | none |
| Replay consumers outside `Session` | `runtime::clip`, `app` and `web` verify, `agent` `load`: they call `from_replay`, so each refuses a version 3 replay with the mismatch sentence (rule 15) until lane G threads a `ContentLibrary` through it. `game::query` and `game::repro` get `_in` forms in the core (MD-7). `goals` runs from goals files without content until lane G. | none |
| Later lanes | See "Lanes after the core" | |

## Glossary

- **Pack**: a unit of content with an id, a version, the game it is for, files at logical paths, and optional mods. Distributed as a folder holding `pack.json` or as one `.lpak` file. Its identity is its **pack hash**.
- **Logical path**: the name of a file inside a pack, such as `levels/cave.json`, independent of any filesystem (rule 2).
- **Content set**: the ordered list of packs a session runs with. Later packs override earlier ones path by path (rule 10).
- **Manifest**: the record of a content set: each pack's id, version and hash in load order, plus the mod runtime when any pack has mods (rule 12). Replays and saves store it.
- **Library**: the packs a host has available (installed, opened or fetched), from which a manifest is resolved back into a content set.
- **Mod**: a WebAssembly module inside a pack, declared in its `pack.json`, run by the game at the hooks the game chooses.
- **Mod API**: what a game offers mods: its hooks, the facts and tables mods may read, the commands mods may issue, and the limits. Declared once by the game as data (rule 18).
- **Hook**: a named point where the game calls every mod that exports a function of that name.
- **Fact**: a named integer the game publishes for one call (the player's x, the wave number). **Table**: a named grid of integers with named columns (one row per enemy: x, y, hp).
- **Command**: a request a mod makes during a call (spawn, heal), buffered and applied by the game after the call succeeds.
- **Fault**: a mod's failure (a trap, running out of fuel, breaking a limit, failing validation); it discards that call's effects and disables the mod for the rest of the session, deterministically (rule 22).
- **Fuel**: the interpreter's instruction budget; a call that runs out stops at the same instruction on every machine.

## Contract seam

Signatures omit visibility, derives and bodies unless they matter.

### `content`

```rust
/// A validated logical path (rule 2). Ordered by its bytes.
struct LogicalPath(String);
impl LogicalPath {
    fn new(text: &str) -> Result<LogicalPath, ContentError>;   // ContentError::Path { path, problem }
    fn as_str(&self) -> &str;
    fn extension(&self) -> Option<&str>;
    fn is_under(&self, prefix: &str) -> bool;
}

/// Caps on what a pack and a set may hold (rule 4). `Limits::DEFAULT` is the engine's; `Limits::new` clamps to it.
struct Limits {
    pack_bytes: u64,      // 512 MiB of file data per pack
    file_bytes: u64,      // 128 MiB per file
    files: u32,           // 65,536 files per pack
    entries: u32,         // 131,072 entries walked in a folder: files, folders and skipped names
    manifest_bytes: u32,  // 64 KiB of pack.json
    mods: u32,            // 16 mods per pack
    module_bytes: u64,    // 4 MiB per WebAssembly module
    packs: u32,           // 64 packs per set
    set_bytes: u64,       // 2 GiB of file data per set
    set_mods: u32,        // 64 mods per set
}

/// pack.json, format 1 (rule 5). Unknown fields are refused.
struct PackManifest {
    format: u32,                 // 1
    id: String,                  // 1 to 64 of [a-z0-9_-], starting with a letter or digit
    version: String,             // MAJOR.MINOR.PATCH, each 0 to 65535, no leading zeros
    game: String,                // the Game::NAME it is for
    title: String,               // 1 to 80 characters
    description: String,         // up to 2000 characters, may be omitted
    authors: Vec<String>,        // up to 16, each 1 to 80 characters
    license: String,             // free text shown to players, up to 200 characters
    requires: Vec<String>,       // pack ids that must load earlier in the set, up to 64
    mods: Vec<ModEntry>,
}
struct ModEntry {
    name: String,                // same rule as a pack id, unique in the pack
    module: LogicalPath,         // a file in this pack ending in .wasm
    api: u32,                    // the game's mod API version it was written for (rule 19)
}

/// A SHA-256 digest, written as 64 lowercase hex digits (rule 6).
struct PackHash([u8; 32]);
impl PackHash { fn of(bytes: &[u8]) -> PackHash; fn to_hex(&self) -> String; fn short(&self) -> String; fn from_hex(text: &str) -> Option<PackHash>; }

/// A pack in memory: its manifest, its files and its hash. Cheap to clone (shared bytes).
struct Pack;
impl Pack {
    fn from_files(name: &str, manifest_json: &[u8], files: Vec<(String, Vec<u8>)>, limits: &Limits) -> Result<Pack, ContentError>;
    fn from_lpak(bytes: &[u8], limits: &Limits) -> Result<Pack, ContentError>;             // rule 7
    fn from_folder(dir: &Path, limits: &Limits) -> Result<Pack, ContentError>;           // rule 8, not on wasm32
    fn to_lpak(&self, compress: bool) -> Vec<u8>;
    fn manifest(&self) -> &PackManifest;
    fn id(&self) -> &str;
    fn hash(&self) -> PackHash;
    fn file(&self, path: &str) -> Option<&[u8]>;
    fn paths(&self) -> impl Iterator<Item = &LogicalPath>;
}

/// The packs a session runs with, in load order (rules 9 to 11). Cheap to clone; Send + Sync.
struct ContentSet;
impl ContentSet {
    fn empty() -> ContentSet;                     // a clone of one shared static, never a new allocation
    fn new(game: &str, packs: Vec<Pack>, limits: &Limits) -> Result<ContentSet, ContentError>;
    fn is_empty(&self) -> bool;
    fn packs(&self) -> &[Pack];
    fn manifest(&self) -> ContentManifest;
    fn file(&self, path: &str) -> Option<&[u8]>;  // from the last pack in the order that has it
    fn source(&self, path: &str) -> Option<&Pack>;
    fn list(&self, prefix: &str) -> Vec<&LogicalPath>;
    fn json<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, ContentError>;
    fn text(&self, path: &str) -> Result<Option<&str>, ContentError>;
    fn mods(&self) -> Vec<(usize, &ModEntry, &[u8])>;
    fn cached<T: Any + Send + Sync>(&self, make: impl FnOnce(&ContentSet) -> T) -> Arc<T>;   // rule 11
}

/// What a replay or a save records about its content (rule 12). Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema;
/// unknown fields refused. `ContentRef` derives the same.
struct ContentManifest { packs: Vec<ContentRef>, mods_runtime: Option<String> }
struct ContentRef { id: String, version: String, hash: String }
const MODS_RUNTIME: &str = "abi1+wasmi2.0.6+cfg2";

/// Packs a host has available, by hash.
struct ContentLibrary;
impl ContentLibrary {
    fn new() -> ContentLibrary;
    fn add(&mut self, pack: Pack);
    fn get(&self, id: &str) -> Vec<&Pack>;
    fn resolve(&self, game: &str, manifest: &ContentManifest, limits: &Limits) -> Result<ContentSet, Mismatch>;   // rule 13
}
/// The first difference between a recorded and a loaded manifest (rule 13).
fn compare(recorded: &ContentManifest, loaded: &ContentManifest) -> Result<(), Mismatch>;

/// Derives thiserror::Error, Debug, Clone, PartialEq and Eq, so SessionError and SaveError keep their derives.
enum Mismatch {
    Missing { id: String, version: String, hash: String },
    Changed { id: String, recorded: String, found: String },
    Extra { id: String },
    Order { recorded: Vec<String>, found: Vec<String> },
    Runtime { recorded: Option<String>, current: Option<String> },
    Invalid(String),
}
enum ContentError { Path {..}, Manifest {..}, Container {..}, TooLarge {..}, Hash {..}, Io {..}, Symlink {..}, Set {..}, Parse {..} }
fn pack_schema() -> serde_json::Value;
```

### `game` additions

```rust
trait Game {
    /// Builds the first state with the session's content (rule 14). By default it ignores the content and calls
    /// `init_launched` with the launch context, or `init` without one, so every existing game is unchanged.
    fn init_content(config: &Self::Config, seed: u32, launch: Option<&LaunchContext>, content: &ContentSet)
        -> Result<Self::State, ConfigError>;
}
impl TickCtx {
    fn content(&self) -> &ContentSet;           // the empty set unless the session gave one
    fn with_content(self, content: ContentSet) -> TickCtx;
    /// A presentation-only line from a mod (rule 24): never hashed, recorded or replayed.
    fn mod_log(&mut self, slot: usize, line: String);
}
impl<G: Game> Session<G> {
    fn with_content(config: G::Config, seed: u32, launch: Option<LaunchContext>, content: ContentSet, every: u32) -> Result<Session<G>, SessionError>;
    fn from_json_in(config: serde_json::Value, seed: u32, launch: Option<LaunchContext>, content: ContentSet, every: u32) -> Result<Session<G>, SessionError>;
    fn unrecorded_in(config: G::Config, seed: u32, content: ContentSet) -> Result<Session<G>, SessionError>;
    /// `resume_launched` with content: checks the config with `init_content` and this set, never with the empty set.
    fn resume_in(config: serde_json::Value, seed: u32, tick: u32, state: G::State, launch: Option<LaunchContext>, content: ContentSet, every: u32) -> Result<Session<G>, SessionError>;
    fn from_replay_in(replay: &GameReplay, library: &ContentLibrary, every: u32) -> Result<Session<G>, SessionError>;
    fn content(&self) -> &ContentSet;
    fn mod_logs(&self) -> &[(usize, String)];   // the last step's; `seek` clears them
}
fn verify_in<G: Game>(replay: &GameReplay, library: &ContentLibrary) -> Result<Option<GameDivergence>, SessionError>;
// game::query: first_tick_in, spans_in, count_in; game::repro: reproduce_in, session_at_in. Each takes `library: &ContentLibrary`
// after its existing arguments and builds sessions with `from_replay_in`; the existing forms refuse content (rule 15).
enum MomentError { /* ..., */ Content }                             // rule 17a
impl<G: Game> Shell<G> { fn load_session_in(slot: SaveSlot, library: &ContentLibrary, every: u32) -> Result<Session<Shell<G>>, SessionError>; }
const GAME_REPLAY_CONTENT_VERSION: u32 = 3;
const SAVE_CONTENT_FORMAT_VERSION: u32 = 3;   // SAVE_FORMAT_VERSION stays 2: what a save without content writes
struct GameReplay { /* ..., */ content: Option<ContentManifest> }   // version 3 only
enum SessionError { /* ..., */ Content(Mismatch) }
struct SaveFile { /* ..., */ content: Option<ContentManifest> }     // format 3 only
struct SaveSlot { /* ..., */ content: Option<ContentManifest> }     // Shell's slots, rule 16a
enum SaveError { /* ..., */ Content(Mismatch) }
impl<G: SaveGame, S: SaveStore> Saves<G, S> {
    /// Loads a slot, resolving the save's own manifest in `library` (rule 16).
    fn load_in(&self, slot: &str, library: &ContentLibrary, every: u32) -> Result<Session<G>, SaveError>;
}
```

### `mods`

```rust
/// What a game offers mods (rule 18). Serialize, Deserialize, JsonSchema; built once, in a `LazyLock`.
/// Every name (hook, fact, table, column, command, parameter) matches `[a-z][a-z0-9_]{0,31}`, is unique within its kind (columns
/// within their table), and the builders panic with a message naming the bad name, which surfaces the first time the `LazyLock`
/// is read, in every test of the game. The column name `len` and the hook name `memory` are reserved.
struct ModApi { version: u32, oldest: u32, hooks: Vec<HookSpec>, facts: Vec<FactSpec>, tables: Vec<TableSpec>,
                commands: Vec<CommandSpec>, limits: ModLimits }
struct HookSpec { name: String, params: Vec<String> /* at most 4, each i64 */, returns: bool /* one i64 */, doc: String }
struct FactSpec { name: String, doc: String }
struct TableSpec { name: String, columns: Vec<String> /* at most 16 */, max_rows: u32, doc: String }
struct CommandSpec { name: String, params: Vec<String> /* at most 4, each i64 */, doc: String }
struct ModLimits {
    fuel_per_call: u64,            // default 1,000,000
    fuel_per_tick: u64,            // default 2,000,000 per mod
    fuel_per_tick_total: u64,      // default 8,000,000 for all mods together
    memory_pages: u32,             // default 4 (256 KiB), at most 64
    data_bytes: u32,               // default 256 KiB of data segments
    store_keys: u32,               // default 1024 per mod
    commands_per_call: u32,        // default 256
}
impl ModApi {
    fn new(version: u32) -> ModApi;                       // oldest = version
    fn oldest(self, oldest: u32) -> ModApi;
    fn hook(self, name: &str, params: &[&str], returns: bool, doc: &str) -> ModApi;
    fn fact(self, name: &str, doc: &str) -> ModApi;
    fn table(self, name: &str, columns: &[&str], max_rows: u32, doc: &str) -> ModApi;
    fn command(self, name: &str, params: &[&str], doc: &str) -> ModApi;
    fn limits(self, limits: ModLimits) -> ModApi;
    fn fact_index(&self, name: &str) -> Option<usize>;    // and table_index, command_index
    fn schema(&self) -> serde_json::Value;                // rule 30
}
const RUNTIME: &str = "abi1+wasmi2.0.6+cfg2";           // equals content::MODS_RUNTIME

/// The mods of a session, kept in the game's state at the field `mods` (rule 20). Serialize, Deserialize, Clone, HashState.
struct ModHost;
struct Slot { pack: String, name: String, module_hash: String }
struct Fault { tick: u32, kind: FaultKind, reason: String }
enum FaultKind { Invalid, Trap, OutOfFuel /* fuel_per_call */, TickBudget /* fuel_per_tick, the mod's own */, Limit, Host }
impl ModHost {
    fn new(api: &ModApi, content: &ContentSet) -> ModHost;   // never fails; a bad mod starts faulted (rule 21)
    fn none() -> ModHost;
    fn slots(&self) -> &[Slot];
    fn fault(&self, slot: usize) -> Option<&Fault>;
    fn store(&self, slot: usize) -> Option<&BTreeMap<i32, i64>>;
    fn call(&mut self, api: &ModApi, ctx: &mut TickCtx, hook: &str, args: &[i64], view: &ModView) -> Outcome;   // rule 22
}
struct ModView;
impl ModView {
    fn new(api: &ModApi) -> ModView;                       // every fact 0, every table empty
    fn set_fact(&mut self, index: usize, value: i64);
    fn push_row(&mut self, table: usize, row: &[i64]);     // rows past max_rows are dropped and counted
}
struct Outcome { results: Vec<(usize, i64)>, commands: Vec<Command>, faulted: Vec<usize>, skipped: Vec<usize> /* total budget spent, rule 22 */ }
struct Command { slot: usize, kind: usize, args: [i64; 4] }
```

### ABI 1: what a module may import

Every function import names one of four modules; anything else, and any imported memory, table or global, is refused at load (rule 21). Facts, tables and commands are imported by name, so a game may add or reorder them without breaking mods (rule 19). All values are integers.

| Module and name | Signature | Meaning |
| --- | --- | --- |
| `linterna` `tick` | `() -> i32` | The current tick. |
| `linterna` `rand` | `(stream: i32, id: i32) -> i32` | `ctx.rand(0x8000_0000 \| slot << 16 \| (stream & 0xffff), id)`: the session's random numbers in a stream space of the mod's own (rule 25). |
| `linterna` `get` | `(key: i32) -> i64` | The mod's stored value at `key`, 0 if unset; sees this call's own `set`s. |
| `linterna` `set` | `(key: i32, value: i64)` | Stores a value (0 removes the key); a new key past `store_keys` traps. |
| `linterna` `emit` | `(id: i32, value: i32)` | An event of kind `"mod"`, at most 64 per call. |
| `linterna` `log` | `(ptr: i32, len: i32)` | Up to 256 bytes from the module's exported `memory` as a log line (invalid UTF-8 replaced), at most 16 per call; presentation only. Out-of-bounds traps. |
| `fact` `<fact>` | `() -> i64` | The game's fact of that name for this call. |
| `table` `<table>.len` | `() -> i32` | Rows in that table for this call. |
| `table` `<table>.<column>` | `(row: i32) -> i64` | One cell; a row out of range traps. |
| `command` `<command>` | one `i64` per parameter, no result | Buffers the command; more than `commands_per_call` traps. |

Exports: each hook is a function export named exactly as the hook, taking the hook's parameters as `i64` and returning one `i64` when the hook `returns`; an export with a hook's name but another signature is a validation failure. A module that logs exports its memory as `memory`. Other exports are ignored.

## Fixed rules

### Packs

1. **Two forms, one pack.** A pack is a folder whose root holds `pack.json`, or an `.lpak` file. The same files and manifest give the same pack and the same hash in either form (rule 6).
2. **Logical paths.** 1 to 200 bytes of components joined by `/`, at most 16 components. Each component is 1 to 64 bytes of lowercase ASCII letters, digits, `_`, `-` and `.`; is not `.` or `..`; does not start or end with `.`; and is not a reserved device name (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`, with or without an extension). So there is no leading or trailing `/`, no empty component, no `\` and no `:`. Lowercase only (decision 10); the error says to use lowercase. `pack.json` at the root is the manifest, never a file entry. A broken rule is `ContentError::Path` naming the path and the rule; nothing is ever joined to a filesystem path except in `from_folder`, after validation.
3. **Files are bytes.** A pack's files are opaque bytes at logical paths; typed readers (rule 10, lanes R, A and D) interpret them when asked.
4. **Limits.** Every reader checks `Limits` before allocating, with checked arithmetic: the manifest's size before parsing; each file's declared size before reading or inflating it (inflating uses `miniz_oxide`'s `decompress_to_vec_with_limit`, so a bomb costs at most the declared size); the running total against `pack_bytes`; the file count against `files` (in a folder, every entry walked also counts against `entries`); the number of mods and each module's size. `ContentSet::new` checks `packs`, `set_bytes` and `set_mods`. A broken limit is `ContentError::TooLarge` naming what and the limit. Hosts may lower limits, never raise them (`Limits::new` clamps); the web and mobile hosts lower `set_bytes` and `pack_bytes` to what a phone or a browser tab can hold (lanes W and M).
5. **The manifest.** `pack.json` is UTF-8 JSON, format 1, with the fields of `PackManifest`; unknown fields, a missing required field or a value that breaks its rule are `ContentError::Manifest` naming the field. A higher `format` is refused with "made for a newer Linterna (pack format N, this one reads 1)". Every `ModEntry::module` is a file in the pack ending in `.wasm` and within `module_bytes`; mod names are unique in the pack; `requires` holds valid ids, not the pack's own.
6. **The pack hash.** SHA-256 over: the bytes `linterna-pack-1\n`; the length (little-endian `u64`) and bytes of the manifest written by `serde_json::to_vec` of the parsed `PackManifest` (field order fixed by the struct, so whitespace and key order in the file do not matter); then for each file in logical-path order its path length (`u16`), path, size (`u64`) and the SHA-256 of its bytes. Compression and container layout do not change it. Written as 64 lowercase hex digits; tools show the first 12.
7. **`.lpak`, container version 1.** Little-endian: the magic `LPAK`, the version (`u32`, 1), the manifest length (`u32`) and bytes, the file count (`u32`), then per file its path length (`u16`), path bytes, method (`u8`: 0 stored, 1 raw DEFLATE), size (`u64`, uncompressed), stored length (`u64`) and the SHA-256 of the uncompressed bytes; then every file's stored bytes in table order, and nothing after. The reader refuses a wrong magic, a higher version ("made for a newer Linterna"), paths not in strictly increasing byte order (so no duplicates), an unknown method, a stored file whose stored length differs from its size, data that does not inflate to exactly `size` bytes, a digest that does not match (`ContentError::Hash` naming the path), lengths that overrun the file, and trailing bytes. `to_lpak` writes files in path order, deflating each (level 6) when asked and smaller, otherwise storing it.
8. **Folders.** `from_folder` walks the folder in sorted order without following links. Each entry is checked with `symlink_metadata`: a symbolic link at any depth, the root included, is `ContentError::Symlink`; anything that is not a regular file or a directory is refused. Names starting with `.` (`.DS_Store`, `.git`) are skipped with everything under them; every other name must form a valid logical path (rule 2), so a stray `Thumbs.db` is an error naming it. Files count against `files`, exactly as in an `.lpak`, so the two forms agree; every entry walked, folders and skipped names included, also counts against `entries`, and folders deeper than 16 components are refused, so a tree of empty folders cannot run unbounded. A file is opened, its open handle's metadata must be a regular file and (on Unix) the same device and inode as the check, so a file swapped for a link or a pipe in between is refused, and it is read through a cap of its checked size plus one byte, more being `TooLarge`. Not compiled for `wasm32`.

### Content sets

9. **Order and checks.** `ContentSet::new` takes packs in load order and refuses, with `ContentError::Set` naming the pack: a pack for another game, two packs with the same id, a `requires` id not loaded earlier, and the set limits of rule 4. The empty set is valid.
10. **Overlay.** `file(path)` returns the bytes from the last pack in the order that has the path, so a later pack replaces an earlier one's file. `list` merges every pack's paths. A game uses its embedded assets when the set has no file at a path. `json` and `text` check UTF-8 and parse, naming the pack and path in `ContentError::Parse`.
11. **Immutable and shared.** A set never changes after `new`; clones share it. `cached` computes a value once per set and type and shares it with every clone; `make` must be a pure function of the set alone (never of a game's API or anything else) and must not call `cached` on the same set (the guide says it would deadlock).
12. **The manifest.** `manifest()` lists every pack's id, version and hash in load order; `mods_runtime` is `MODS_RUNTIME` when any pack declares a mod, otherwise absent. Two sets with equal manifests behave identically.
13. **Resolving and comparing.** `ContentLibrary::resolve` checks the manifest's pack count against `Limits::packs` first, then for each recorded pack in order takes the library's pack with that exact hash; if none has the hash but one has the id, that is `Mismatch::Changed`; if none has the id, `Mismatch::Missing`. The resolved packs must form a valid set (else `Mismatch::Invalid`), and the result's manifest must `compare` equal to the recorded one. `compare(recorded, loaded)` reports the first difference in the order Missing, Changed, Extra, Order, Runtime, where Runtime means the recorded `mods_runtime` differs from what this engine would record. Nothing is substituted, reordered or dropped. `ContentLibrary` holds what the host adds; hosts that run long bound it (lane G).

### Sessions, replays and saves

14. **Content is session identity.** `with_content`, `from_json_in`, `unrecorded_in` and `resume_in` store the set and check the config with `G::init_content(config, seed, launch, &content)`; every `TickCtx` the session makes, in `step` and in `seek`, carries the set. The existing constructors pass the empty set, whose default `init_content` is today's `init_launched` or `init`, so a game that never mentions content behaves exactly as before, to the hash. A session's set never changes; `relaunched`, seeking and every rebuild from snapshots keep it. `TickCtx::new` holds no set and `content()` then returns a shared static empty set, so no allocation is added per tick.
15. **Replays.** A session with a non-empty set records `content: Some(manifest)` and replay version 3 (with or without a launch context); a session with the empty set records exactly what it records today (version 1 or 2, no `content` key). `supported_version` accepts version 3 only with `content` present and holding at least one pack; `content: Some` with no packs is `SessionError::Version(3)`. `Session::from_replay` on a version 3 replay is `SessionError::Content(Mismatch::Missing { .. })` for its first pack; `from_replay_in` resolves the manifest in a library (rule 13) and refuses with `SessionError::Content(mismatch)`. `verify_in` verifies through `from_replay_in`. An older engine refuses a version 3 replay with its existing `SessionError::Version(3)`. Every consumer that calls `from_replay` therefore refuses content replays with a clear error until lane G gives it a library.
16. **Saves.** A save of a session with content records the manifest and is format version 3; saves without content stay format 2 and load as today. `Saves::load_in(slot, library, every)` resolves the save's own manifest in the library (rule 13), refuses with `SaveError::Content(mismatch)`, and otherwise resumes with `resume_in` and that set, so installing an unrelated pack never breaks an old save. `Saves::load` of a format 3 save is `SaveError::Content(Mismatch::Missing { .. })`. Hosts that loaded the session with a set of their own compare it with the save's manifest (`compare`) before offering the load. `SAVE_FORMAT_VERSION` stays 2 (what a save without content writes, so existing tests and saves are unchanged); `SAVE_CONTENT_FORMAT_VERSION` is 3 and is what the newer-format check compares against. A format 3 save without `content`, with `content` holding no packs, or a format 2 save with `content`, is `SaveError::Corrupt`. The state version, migration and checksum rules are unchanged; an older engine refuses format 3 with `NewerFormat`. `runtime::game_saves` names `SaveError` variants in a `match`; MD-7 adds `Content` there with the toast "Needs content that is not installed".
16a. **Shell.** `Shell<G>` implements `init_content` by calling `G::init_content` with the same set and keeps the set's manifest beside its save history, which is never serialized or hashed (so the state and hash of every existing `Shell` game are unchanged); `TickCtx::at_seed_tick` gives the inner context the outer one's set, and the outer context takes the inner one's mod logs back with its events; `start_new_run` takes the set from the tick's context and restarts with `G::init_content` and no launch context, as it does today. `SaveSlot` has no version field: it gains `content: Option<ContentManifest>`, written only when present, so an older reader refuses a slot with content through `deny_unknown_fields` and a slot without content is byte-identical to today's. `Shell::<G>::load_session_in(slot, library, every)` resolves it, while `Shell::load_session` and `Shell::load` refuse a slot with content with the mismatch error; a slot whose `content` holds no packs is refused as a parse error. `start_new_run` is reached through the private `tick_menu` and `tick_ended`, which today take no context; MD-8 passes the tick's context down to them (all private). Under `Shell` a game's mods sit at `/inner/mods`; the agent runs games as plain `Session<G>`, where they sit at `/mods`. A `Session<Shell<G>>` with content therefore behaves like a `Session<G>` with it.
17. **Errors follow the existing style.** `SessionError::Content` and `SaveError::Content` display as "the replay needs content that is not loaded: ..." and "the save needs content that is not loaded: ..." followed by the mismatch's sentence, such as "pack dodge-tougher 1.0.0 (sha256 3f2a9c01b7e4) is not available" or "pack dodge-tougher was recorded with sha256 3f2a9c01b7e4 but the available one is 91c0d2e4a5b6". The agent maps both to its replay error code (its `session_error` match is exhaustive, so MD-6 adds the arm); the window's toast shows the sentence.
17a. **Moment links refuse content.** A moment link carries a config, seed and inputs, not packs. The functions that make a link from a replay (in `game::moment` and `game::moment::open`) check `replay.content` first and return `MomentError::Content` ("moment links cannot carry content packs yet"); `MomentRun::from_replay` keeps its signature, and opening a link never builds a session with content. Lane G may add a manifest to links later.

### Mods

18. **The game shapes the API.** A game that takes mods declares one `ModApi` (in a `LazyLock`), keeps a `ModHost` in a top-level state field named `mods` (so agents find it at `/mods`), builds it in `init_content` with `ModHost::new(&API, content)`, calls `host.call(&API, ctx, hook, args, &view)` from `tick` wherever it wants mods to act with a `ModView` filled from its state, and applies the returned commands with its own code, validating every argument as it would any input. Mods never touch game state directly.
19. **API versions and names.** A mod's `api` must lie in `oldest..=version` of the game's `ModApi`, or it starts faulted with "written for API N; this game accepts A to B". Because facts, tables, columns and commands are imported by name, adding or reordering them never breaks a mod; removing or changing one raises `oldest`, and a mod importing a name the game no longer has starts faulted naming it.
20. **Mod state lives in the game's state.** `ModHost` holds each mod's identity (pack id, name, module hash), its store (`BTreeMap<i32, i64>` with no zero values), its fault (`tick`, `kind`, and a `reason` for people), and the fuel spent in the current tick (`(tick, spent)` per mod and in total). `HashState` writes every slot, every store entry in key order, every fault's tick and kind code (never the reason text, so hashes do not depend on interpreter message wording) and the fuel record; a `ModHost` with no slots writes nothing at all, so a game that adds a `mods` field keeps every committed hash when no mod is loaded. It serializes and clones, so snapshots, seeking, saves, the agent's `state` tool and replay queries see it with no extra work. Deserializing refuses a store with more than 65,536 entries or any zero value, a fuel record above the limits' maxima, and a fault or fuel tick that is not a `u32`; all budget arithmetic saturates, so a tampered save can neither panic in a debug build nor wrap in a release build. A module's memory never outlives a call (rule 22), so there is no hidden state.
21. **Scanning and validation.** Once per content set, `mods` scans each module's bytes (cached with `ContentSet::cached`; API-independent) with `wasmparser`'s non-validating `Parser`, pinned to the version `wasmi` itself uses: it refuses a module whose version is not 1 or that has a component, an unknown section or a repeated section (the non-validating parser accepts a section twice, which would let a module pass every per-section cap), refuses duplicate imports (same module and name), and caps imports at 256, exports at 256, types at 1,024, functions at 4,096, globals at 1,000, element segment items at 4,096, data segments at 1,000 (the most `EnforcedLimits::strict()` allows; its fields cannot be changed), and tables at one with an initial size of at most 1,024 elements; it sums the data segments' bytes and reads the defined memory's initial and maximum pages. Anything it cannot read is `Invalid` with the parser's offset. Then it compiles it with one fixed `wasmi::Config` (revision `cfg1`): floats off, SIMD and relaxed SIMD off (not compiled in), memory64, multi-memory, tail calls, wide arithmetic, custom page sizes and extended constants off, reference types, bulk memory, multi-value, sign extension, mutable globals and saturating conversions on (what Rust's `wasm32-unknown-unknown` emits), start functions refused, eager compilation (every function validated and translated at load, never mid-tick), fuel metering on, a maximum recursion depth of 512, and `EnforcedLimits::strict()`. `ModHost::new` then checks each module against the game's `ModApi`: its `api` range, every import against ABI 1 and the API's names with exact signatures, no imported memory, table or global, a defined memory of at most `memory_pages` initial pages, data segments of at most `data_bytes`, each hook export's signature. A module whose instantiation charge (rule 22) exceeds `fuel_per_call` can never run and starts faulted with kind `Limit`. A module that fails starts faulted (kind `Invalid`) with a reason naming the first problem ("imports env.fd_write, which is not part of the Linterna mod API", "uses floating point, which mods may not"). Scanning, compiling and checking are pure functions of the bytes and the API, so they give the same verdict everywhere. Compiling a 4 MiB module eagerly happens once per set, in `init_content`, on the thread that builds the session. The `wasmi::Engine` lives inside the value cached per `ContentSet`, never in a global, so dropping the last clone of a set frees its compiled code in a long-running agent server.
22. **Calls and faults.** `call` first checks the host's slots against the set's compiled modules (count, pack ids, names, module hashes); on any difference (a tampered or mismatched save) every slot faults with kind `Host`, without indexing blindly. Then it runs `hook` on each live mod that exports it, in load order. Before each call the fuel records reset if their tick differs from `ctx.tick()`. The instantiation charge is `2,000 + 512 * initial pages + data bytes / 16 + 8 * (imports + functions + globals + element items + table elements + exports past 16 + types past 16)`, from the scan (`cfg2`; MD-15 added exports and types, which the interpreter builds again on every call). If what is left of `fuel_per_tick_total` cannot pay the charge, this mod and every later one are skipped for the rest of the tick without a fault and listed in `skipped` (a hungry early mod spends the shared budget, never an honest later mod's life). If what is left of the mod's own `fuel_per_tick` cannot pay it, the mod faults with `TickBudget`. Otherwise the call's fuel is the smallest of `fuel_per_call`, the mod's own remaining `fuel_per_tick` and the remaining `fuel_per_tick_total`, minus the charge; running out of it faults with `OutOfFuel` when `fuel_per_call` was the smallest, `TickBudget` when the mod's own budget was, and skips the mod (recording the fuel spent, discarding the call, no fault) when the shared total was. Then a fresh `wasmi::Store` with `StoreLimits` (memory at most `memory_pages` pages, one instance, one table of at most 10,000 elements), instantiate, call. Host functions read the `ModView` and the mod's store, and append to that call's buffers: store writes (read by later `get`s in the call; new keys count toward `store_keys`), commands, events and logs. On success the buffers commit in order and the fuel spent (charge plus consumed) is recorded; on any failure (instantiation, a trap, out of fuel, a host function's refusal) the buffers are discarded, the fuel is recorded as fully spent, the mod is faulted with its kind and an event `mod_fault` with the slot as id is emitted, and the slot is listed in `faulted`. A faulted mod is never called again in that session. `memory.grow` past the limit returns -1, as the specification says. Host functions check every argument and trap instead of panicking; they are tested with arbitrary arguments (test 15). There is no `catch_unwind`: a panic would be an engine bug, the same on every platform.
23. **Determinism of mod code.** The interpreter is pure Rust with no JIT; integer instructions have exactly specified results; floats are refused (rule 21); memory starts zeroed and data segments apply identically each call; limits trip at the same instruction everywhere; host functions read only the view, the mod's own store, the tick and the session's random numbers. Mods have no clock, host randomness, threads, filesystem, network or view of the host. So a call depends only on the module, the API, the view, the store, the arguments, the seed and the tick. `RUNTIME` names the ABI, the interpreter version and the `Config` revision; a test checks that `Cargo.lock`'s entry for `wasmi` is 2.0.6 and that its own dependency entries name `wasmi_core`, `wasmi_ir` and `wasmi_collections` 2.0.6 and `wasmparser` 0.228.0 (another `wasmparser` that `wat` pulls in for tests does not matter), and a golden test pins the exact fuel a reference module consumes and where an infinite loop stops, so a lock update that changes fuel accounting fails the gate until `RUNTIME` is raised. A replay or save recorded under another runtime is refused (rule 13), never re-run.
24. **Logs are output, never state.** Log lines go to `TickCtx::mod_log`, which keeps them beside the events but outside the recorded tick output; `Session::mod_logs` returns the last step's, and `seek` clears them. They are not hashed, saved or replayed.
25. **Random numbers.** A mod's `rand` streams sit at `0x8000_0000 | slot << 16 | (stream & 0xffff)`, so mods cannot collide with each other; games keep their own streams below `0x8000_0000` (the guide says so).
26. **Budgets.** A call to one small module (one page, a few hundred instructions) costs under 5 microseconds on the reference Mac (instantiation plus the call; about 1.3 microseconds measured while writing this contract). With the defaults, mods together do at most 8 million fuel units of work per tick.

### Hosts and platforms

27. **Netplay waits for lane N.** Netplay never sees a `ContentSet` today; until lane N adds the manifest to the room handshake, hosts (lane H) offer no online play for a session with content.
28. **Desktop.** Lane H: the window loads packs from `data_dir/packs/` (folders and `.lpak`, in the order a `packs/order.json` lists) and from `Play::packs(paths)`; a pack that fails to load is listed in a toast and the console and skipped; `Play::content(set)` passes a prepared set; loads use `load_in` with the folder's library.
29. **Web, iOS and Android.** `content` is pure Rust with no filesystem use outside `from_folder` (not built for `wasm32`); `mods` uses `wasmi`, an interpreter, so mods run in the browser (inside the game's own WebAssembly module), on iOS (no JIT needed; decision 7 covers distribution policy) and on Android. Lane W fetches `.lpak` files by URL with size checks as bytes arrive and caches them by hash in IndexedDB; lane M imports `.lpak` files into app storage through the system file picker and share sheet. Default page caps are small (rule 21), so a phone's memory limit is never what stops a mod.
30. **Agent-first.** Lane G: `games` and `schema` report the pack schema (`pack_schema()`) and the game's `ModApi::schema()` (which lists hooks, facts, tables, columns and commands by name with their import signatures, the ABI's `linterna` functions, the limits, `RUNTIME` and the state pointer `/mods`); `open` takes `packs` (paths inside the server root) and reports each pack's load error; `load` and `verify` resolve manifests in a bounded library of the server's `packs/` folder and the packs opened so far; step results carry mod logs; the replay consumers get `_in` forms; `linterna pack build <folder> [-o file.lpak]` (compiling `.wat` mods to `.wasm` with `wat`, so agents can write mods without a toolchain), `linterna pack check <path> [--game <name>]` and `linterna mod-api <game> [--rust]`. In the core, `Session` (headless runs), `Session::state_json` (the `state` tool) and `linterna::screenshot` (which takes a session) already work with content.

### Security

31. **Untrusted by default.** Every pack, module and save is treated as hostile: parsers are strict and bounded (rules 2, 4, 5, 7, 8), reading a pack never writes a file, folder loading never follows a link, a module can reach only ABI 1 (rule 21), which has no filesystem, network, process, clock or host information, and a mod host that disagrees with its modules faults rather than indexing (rule 22). Memory, data, fuel per call, per mod per tick and for all mods per tick, recursion, commands, store keys, events, logs, packs, mods and bytes per set are all capped. Every failure is a value with a message. `unsafe` stays forbidden in `content` and `mods`; `wasmi` and `sha2` have their own `unsafe` internals, as `wgpu` and `png` do.
32. **Players see what runs.** Hosts list the active packs (title, version, authors, the first 12 hex digits of the hash) before play and on the pause screen (lanes H and M).

## Error behavior

| Situation | Result |
| --- | --- |
| A pack folder or `.lpak` breaks any format rule or limit | `ContentError` naming the pack, the logical path and the problem; the host skips that pack and reports it; the game runs |
| A set is invalid (wrong game, duplicate id, missing requirement, set limits) | `ContentError::Set`; the host reports it and starts without content (lane H) |
| A replay, save or Shell slot needs content that is missing, changed, reordered, extra or under another runtime | `SessionError::Content` or `SaveError::Content` with the mismatch sentence; nothing is loaded |
| A module fails scanning or validation | That mod starts faulted (`Invalid`) with the reason, visible in state; other mods and the game run |
| A mod traps, runs out of fuel or breaks a limit during a call | That call's effects are discarded, the mod is faulted from that tick, `mod_fault` is emitted, the game runs on; every run of the replay faults at the same tick |
| A save's mod host disagrees with the loaded modules | Every mod faults (`Host`) at the first call; the game runs |
| A game reads a pack file that does not parse | `ContentError::Parse`; the game decides (usually `init_content` returns `ConfigError` naming the pack and path) |
| An older engine meets a version 3 replay or a format 3 save | Its existing `SessionError::Version(3)` or `SaveError::NewerFormat` |

## Conformance tests

All run headless in the gate. Test files are new files in each crate's `tests/`, listed in its `tests/suite/main.rs`. Temporary folders are unique per call.

### `content` (MD-2 to MD-5)

1. `logical_paths` (rule 2): accepted paths; each refusal by name (empty, leading or trailing `/`, `//`, `.`, `..`, `a/../b`, `\`, `:`, uppercase, a leading or trailing `.`, `con`, `nul.txt`, `com1.png`, a 65-byte component, 17 components, a 201-byte path, non-ASCII, NUL); a proptest that no accepted path has a `..`, `.` or empty component, a leading `/`, `\` or `:`.
2. `pack_manifest` (rule 5): a full manifest round-trips; each bad field is refused naming it; unknown fields; format 2 says newer; duplicate mod names; a self-requirement; the pack schema names every field. `pack_hash` (rules 5, 6): a mod module missing or not `.wasm`; the SHA-256 standard vectors; the hash of a small pack equals a value computed independently (Python's `hashlib`) and committed; key order and whitespace do not change it; any byte, path or field does; limits on file count, file size and duplicates.
3. `lpak` (rules 4, 7) and `folder_packs` (rule 8): `.lpak` round-trips stored and compressed with an equal hash; wrong magic, version 2, truncation at every byte offset, a trailing byte, a flipped digest, unsorted and repeated paths, an unknown method, a stored length that differs from the size, a DEFLATE bomb declaring less or more than it inflates to, a huge declared size, too many files, a manifest length past the limit, a `..` path; a proptest of random byte flips never panics. A folder pack equals its `.lpak` and skips dotfiles; an uppercase name is refused by name; a file past `file_bytes` is refused; a missing `pack.json`; a link to a file outside, a link to a folder, a link inside a subfolder and a linked root are each `Symlink`; a wide tree of empty folders stops at the `entries` cap while the same number of files in an `.lpak` passes `files`.
4. `content_sets` (rules 9 to 12): later packs override; `list` merges; `source`; wrong game, duplicate id, unmet and out-of-order requirements, too many packs, mods and bytes; `manifest` order and `mods_runtime`; `json` and `text` name the pack and path; `cached` runs `make` once across clones; `empty()` clones share one allocation.
5. `content_library` (rule 13): exact resolution; Missing, Changed, Runtime, Invalid and a too-long manifest; `compare` reports Extra and Order; each message is one sentence with the id and hash prefixes.

### `game` (MD-6 to MD-8)

6. `content_sessions` (rules 14, 15): a test game reads a number from its pack in `init_content` and a file through `ctx.content()` every tick; seeking back and forward reproduces the hashes; `relaunched` keeps the set; a test game run through the old constructors and through `with_content` with the empty set gives equal hashes, and its replay has no `content` key and keeps its version.
7. `content_replays` (rules 15, 17): version 3 with the manifest; `from_replay` refuses with the needs-content sentence; `verify_in` passes; a changed byte gives `Changed`, a missing pack `Missing`; a version 3 replay without `content`, one whose `content` holds no packs, and a version 1 replay with it are `Version`.
8. `content_saves` (rules 16, 17): a save with content is format 3, loads with `load_in` and plays on with the original's hashes; `load` refuses; changed, missing and reordered packs refuse; installing an unrelated pack in the library does not; a save without content stays format 2 and loads as before.
9. `shell_content` (rule 16a): a `Session<Shell<G>>` with content reaches the inner game's `init_content` and `ctx.content()`, keeps the set across `start_new_run`, and a `SaveSlot` with content reloads with `load_session_in` and is refused by `load_session` and `load`; a `Shell` game without content has the same state JSON and hash as before.
10. `moment_links_refuse_content` (rule 17a): making a link from a content replay is `MomentError::Content`; a replay without content still makes the same link as before.
10a. `replay_consumers_in` (rules 15, 17): `query::first_tick_in`, `spans_in`, `count_in`, `repro::reproduce_in` and `session_at_in` run a content replay with its library; the forms without a library refuse it with the needs-content sentence.
10b. `content_save_formats` (rule 16): a format 3 save without `content` or with no packs in it, and a format 2 save with it, are `Corrupt`; format 4 is `NewerFormat` naming 3 as supported; `seek` clears `mod_logs`.

### `mods` (MD-9 to MD-12)

11. `module_validation` (rules 19, 21): written in WAT: a valid mod loads; a float instruction, an `f64` parameter, an import from `env`, a `linterna` import with the wrong signature, an unknown fact or command name, an imported memory, initial pages past the limit, data past `data_bytes`, a start function, a SIMD instruction, a hook export with the wrong signature, an API version outside the range, a duplicate import, two tables, a table past 1,024 elements, a module at each scan cap plus one (and one exactly at it, which loads), a module whose charge exceeds `fuel_per_call` (`Limit`) and bytes that are not WebAssembly each start faulted (`Invalid` unless named) with a reason naming the problem, while a valid mod in the same set runs; a module using reference types and bulk memory, as Rust emits, loads; a proptest of random byte flips and truncations over a valid module never panics the scan. `mod_api_names`: a bad name, a duplicate, the column `len` and the hook `memory` each panic naming the name.
12. `mod_calls` (rules 20, 22, 24): commands, store writes (read-your-writes, 0 removes), events and logs commit in order; a mod that issues a command and then traps leaves nothing behind and is faulted at that tick with `mod_fault`; a faulted mod is not called again; a later mod still runs; logs reach `Session::mod_logs` and not the hash.
13. `mod_limits` (rules 21, 22, 31): an infinite loop runs out of fuel (`OutOfFuel`); repeated calls in one tick cross the mod's `fuel_per_tick` (`TickBudget`), and the budget resets next tick; an early hungry mod that spends `fuel_per_tick_total` leaves a later honest mod skipped, not faulted, and the honest mod runs next tick; deep recursion; `memory.grow` past the limit returns -1; too many commands, store keys past the limit, a table row out of range and `log` out of bounds each fault; none panics and the game ticks on.
14. `mod_host_tampering` (rules 20, 22): a deserialized host with a wrong slot count, name or module hash faults every mod with `Host` at the first call; a store with too many entries or a zero value, and a fuel record above the limits, do not deserialize; a host whose spent fuel equals the budget runs the next tick without overflow.
15. `host_functions_never_panic` (rule 22): a proptest calls a mod that passes arbitrary arguments to every ABI function; each call commits or faults.
16. `mod_runs_replay_exactly` (rules 15, 16, 20, 23): a test game with two mods (one using `rand`, `get`, `set` and commands, one that faults at tick 300) runs 1,000 scripted ticks twice with equal hash sequences, whose final hash is committed so other platforms can compare; its replay verifies with `verify_in`; seeking back across the fault and forward again reproduces the hashes; a save at tick 500 loads with `load_in` and plays on identically; one changed byte in either module refuses the replay with `Changed`.
17. `runtime_identity` (rules 12, 23): `mods::RUNTIME == content::MODS_RUNTIME`; `wasmi`'s entry in `Cargo.lock` names exactly the interpreter crate versions of rule 23. `golden_fuel` (rule 23, MD-10a, when calls exist): a reference module consumes an exact, committed amount of fuel and an infinite loop stops after an exact count.
18. `api_schema` (rule 30): `ModApi::schema()` lists every name with its import signature, the `linterna` functions, the limits, `RUNTIME` and `/mods`; `pack_schema()` names every manifest field.

### Sample and guide (MD-13, MD-14)

19. `dodge_content` (rules 10, 14, 18, 20, 22): Dodge's existing tests and committed fixtures stay byte-identical and pass, among them `crates/app/tests/fixture_hashes_without_ui.rs` and `crates/samples/tests/data/bug_dodge_t120.json`, so its `mods` field with no mods changes no hash; with `crates/samples/packs/dodge-tougher`, Dodge reads its tuning from the pack, the mod's commands change play, the run replays with `verify_in`, and the committed `.wasm` equals `wat::parse_str` of the committed `.wat` once custom sections (names, producers) are stripped from both, so a `wat` update that changes only metadata does not fail it.

## Steps and landing order

Each step is one commit with its tests and a LOG entry, at most 300 changed lines of non-test source. Approvals land first (PROCESS 6.1h).

| Step | What | First red test | Gate flags |
| --- | --- | --- | --- |
| MD-0 | This contract | none | `--no-test-reason "docs only: the mods and runtime content contract"` |
| MD-1 | `wasmi`, `wasmparser`, `sha2`, `wat` approved; `content` and `mods` float-free | `xtask/tests/gate_approves_mod_runtime.rs`, `gate_content_and_mods_are_float_free.rs` | none (hardens the gate: reviewer raises `GATE_EPOCH` and runs a canary after merge) |
| MD-2 | `content`: paths, limits, errors (about 230 lines); plain test files, since the gate refuses `autotests` and `[[test]]` in a new member's first manifest | `logical_paths` | `--allow-new-member content` |
| MD-3a | Manifest, schema (about 220); adopts the merged harness | `pack_manifest` | `--allow-protected-edits crates/content/Cargo.toml` |
| MD-3b | Pack hash, `Pack::from_files` (about 230) | `pack_hash` | none |
| MD-4a | `.lpak` read and write (about 210) | `lpak` | none |
| MD-4b | Folders (about 140) | `folder_packs` | none |
| MD-5a | `ContentSet`, manifest (about 240) | `content_sets` | none |
| MD-5b | `ContentLibrary`, `compare`, `Mismatch` (about 160) | `content_library` | none |
| MD-6a | `game`: session content, `TickCtx`, `init_content` (about 250) | `content_sessions` | `--allow-protected-edits crates/game/Cargo.toml` |
| MD-6b | `game`: replay version 3, `from_replay_in`, `verify_in`, the agent's error arm (about 200) | `content_replays` | `--allow-protected-edits crates/game/tests/moment_link.rs` (the only immutable test with a `GameReplay` literal; the others build replays with `record()`, and source literals in `netplay` and `game::moment` gain `content: None` normally) |
| MD-7a | `game`: saves with content, `load_in`, `game_saves` arm (about 200) | `content_saves`, `content_save_formats` | `--allow-protected-edits crates/game/tests/save_files.rs` (its newer-envelope test uses `SAVE_FORMAT_VERSION + 1`, which becomes the content format; it moves to `+ 2` and `supported: 3`) |
| MD-7b | `game`: moment refusal, `query` and `repro` `_in` forms (about 150) | `moment_links_refuse_content`, `replay_consumers_in` | none |
| MD-8 | `game`: `Shell` content and `SaveSlot` (about 200) | `shell_content` | `--allow-protected-edits crates/runtime/tests/save_write_failure_cleans_up.rs` (its `SaveSlot` literal gains `content: None`) |
| MD-9a | `mods`: `ModApi`, names, schema (about 300); plain test files | `api_schema`, `mod_api_names` | `--allow-new-member mods` |
| MD-9b1 | `mods`: scan and compile once per set (about 240); adopts the merged harness | `module_scan` | `--allow-protected-edits crates/mods/Cargo.toml` |
| MD-9b2 | `mods`: checks against the API (about 130) | `module_validation` | none |
| MD-10a1 | `mods`: `ModView`, `Command`, `Outcome`, import resolution (about 200) | `mod_view` | none |
| MD-10a2 | `mods`: `ModHost`'s state, hashing and serde (about 115); `mods` depends on `game` | `mod_host` | `--allow-protected-edits crates/mods/Cargo.toml` |
| MD-10a3 | `mods`: calls, commit and fault, with `tick`, `get`, `set`, facts and table lengths (about 250) | `mod_call_basics`, `golden_fuel` | none |
| MD-10b | `mods`: the rest of ABI 1 and `game::Randomness` (about 135) | `mod_calls`, `host_functions_never_panic` | none |
| MD-11 | `mods`: budgets, skipping, tampering (about 180) | `mod_limits`, `mod_host_tampering` | none |
| MD-12 | Determinism proof | `mod_runs_replay_exactly`, `runtime_identity` | `--coverage-only` (it adds only tests) |
| MD-13 | `linterna` facade and Dodge's example pack and mod (about 200) | `dodge_content` | `--allow-protected-edits` for `crates/linterna/Cargo.toml` and `crates/samples/Cargo.toml` |
| MD-14 | Guide section | none | `--no-test-reason "docs only: the guide's mods and content packs section"` |

Estimates are non-test source lines. A step that grows past 300 lines splits again, as MD-9b and MD-10a did while building.

### Notes from building (folded in after MD-14)

- MD-19: folder loading trusts the folder not to change while it loads (a writer racing the load could swap a checked subfolder for a link, or on Windows a checked file); `Pack::from_folder` and the guide say so and point untrusted packs to `.lpak`. The guide also recommends lower `Limits` on the web and phones, since a small `.lpak` can inflate to `pack_bytes`.
- MD-17: `log` drops control characters except tab (Unicode `Cc`, so ANSI escapes and C1 controls), and `call` faults a mod with `Host` before running it when its saved store holds more keys than the game's `store_keys`.
- MD-16: `ModApi::limits` also requires `fuel_per_call <= fuel_per_tick <= fuel_per_tick_total`, a mod runs only when the shared remainder covers its whole budget (`min(fuel_per_call, own remainder)`, and at least its charge), so running out of fuel always faults and a skipped mod spends nothing, and each skipped mod emits a `mod_skipped` event (id: the slot, value 0) beside the outcome's `skipped` list.

- `TickCtx::randomness()` returns a `game::Randomness` (the tick's seed and number, `Copy`, with `rand(stream, id)`), so a mod call can draw the session's numbers without holding the context or exposing the seed.
- `ModView` also reads back (`fact`, `rows`, `cell`, `dropped`); `ModHost` also has `is_empty` (for `skip_serializing_if`) and `fuel(slot)`; `mods::check_all(api, content)` gives each mod's verdict without a host.
- `ModHost::call` checks each live mod against the API again before every call, so a save that clears a refused mod's fault faults it again instead of reaching the interpreter; a failed call records the fuel it was given (charge included) as spent.
- A host function's refusal carries its own kind: `Limit` for too many events, logs, commands or store keys, `Trap` for a row out of range or `log` out of bounds. `mod_fault` events carry the slot as id and the kind code as value.

## Lanes after the core

After MD-14, these can run in parallel, each on its own branch, because they touch different crates:

- **R, images**: decode pack PNGs and Aseprite files within size limits, build one merged atlas per content set in which a pack image replaces an embedded sprite of the same name and new images are appended, and remap embedded `SpriteId`s to it in the renderer (presentation only). The renderer needs `&'static Atlas` today, so the lane either changes it to accept a shared atlas or keeps a bounded cache keyed by set hash; it must not leak per session in a long-running agent server. Lazy `.lpak` reading. Pack shaders validated with `naga`.
- **A, sounds**: pack `.wav` and `.ogg` decoded with `hound` and `lewton`, replacing event sounds by name; presentation only.
- **H, desktop host**: `Play::packs`, `Play::content`, the `data_dir/packs/` folder and `order.json`, error toasts, the active-packs list, no online play with content, F9 bug reports recording the manifest.
- **W, web**: fetch with streaming size checks, IndexedDB cache by hash, `web::GameEntry` content.
- **M, mobile**: iOS and Android import, the active-packs list, decision 7's switch.
- **G, agent and CLI**: rule 30, and `_in` forms for `clip`, the `app` and `web` verify paths and `goals`.
- **S, guest SDK**: a small `no_std` crate for writing mods in Rust outside the workspace members, generated declarations from `linterna mod-api --rust`, and a guide on building for `wasm32-unknown-unknown` (or `wasm32v1-none`) with a small stack, checked by a test that loads a module the real toolchain built. Languages whose numbers are floats (AssemblyScript's `number`) need integer types throughout.
- **N, netplay**: the manifest in the room handshake.
- **D, typed readers**: locale tables, Tiled and LDtk maps, `.skel.json` skeletons from packs through their existing pure parsers.

## Decisions (2026-12-20, my calls)

1. **Sandboxed WebAssembly for gameplay mods, run by `wasmi`.** Three options were weighed:
   - *Data-driven only* (packs of JSON the game interprets). Safest and simplest, and every pack can already do it through `ContentSet::json`, but it cannot express behavior the game did not anticipate, which is what the task asks for.
   - *An embedded scripting language.* Rhai (MIT or Apache-2.0, pure Rust) can turn off floats (`no_float`), cap operations and has no filesystem access, so it could be deterministic, and it is approachable. But it ties every mod to one niche language, runs well below an interpreter of compiled code, depends for determinism on a large dynamic runtime (maps, strings, closures) behaving identically across versions, and keeps state in dynamic values that are hard to snapshot, hash and save. Lua through `mlua` binds C with `unsafe` and does not build for `wasm32-unknown-unknown`; pure-Rust Lua implementations are immature.
   - *Sandboxed WebAssembly.* Mods can be written in Rust, C, Zig or anything that compiles to WebAssembly with integer types; the format is a stable standard with integer-exact semantics; validation can reject floats outright; fuel gives a deterministic instruction budget; the sandbox has no capabilities except our imports. It needs an interpreter on iOS (no JIT) and inside the web build. `wasmi` 2.0.6 (MIT or Apache-2.0, pure Rust, no JIT) has exactly the switches needed (see "Current path"). A scratch test on this Mac confirmed a float module is refused at validation, an infinite loop stops with "all fuel consumed", deep recursion with "call stack exhausted", `memory.grow` past the limit returns -1, and instantiating plus calling a one-page module costs about 1.3 microseconds. Wasmtime and Wasmer were not chosen: their compilers are forbidden on iOS and unusable inside the web build, and Wasmtime's Pulley interpreter, while it avoids JIT, brings a far larger runtime with much more `unsafe` and less mature determinism knobs.
2. **Our own `.lpak` container, not zip.** Zip has many dialects, a central directory that can disagree with local headers, and a long history of traversal and overlap bugs; a strict reader is more code than the whole `.lpak` format and another approval. `.lpak` is small, strictly ordered, digest-checked per file and uses the approved `miniz_oxide`. Folders cover authoring.
3. **`sha2` for pack identity.** A non-cryptographic hash would let a hostile pack collide with another and pass a replay or save check. `sha2` (RustCrypto, MIT or Apache-2.0) is already in `Cargo.lock`.
4. **Content as session identity, like the launch context.** The alternative was a `content` field in each game's config, which replays and saves already record. It would make content a per-game convention every host must know, need a process-global lookup of pack bytes during deserialization, and give config errors instead of content errors. The launch context (E4) set the precedent: a new piece of identity in `Session`, a new replay version, a new save format, defaults that leave existing games unchanged.
5. **Stateless calls, state in `ModHost`.** Keeping linear memory alive across ticks would put megabytes of opaque bytes into every snapshot, save and hash, and hide a mod's state from agents. Instantiating per call costs about a microsecond for small modules, is charged as fuel (rule 22), and makes every call a pure function of visible inputs.
6. **`mods` is an opt-in feature of the facade.** The interpreter adds about a megabyte and compile time to every game; most games will not take mods. `content` is always available. The gate builds every feature.
7. **Downloaded mods on iOS are a distribution-policy question.** The interpreter runs on iOS, and bundled mods raise no issue. Running code downloaded after review is constrained by App Store Review Guidelines 2.5.2 and 4.7; some games ship interpreted user code, but each game takes that risk itself. The mobile host (lane M) keeps downloaded mods off on iOS unless the game opts in. Google Play exempts code run in a virtual machine without access to Android APIs, which describes these mods. Owner decision 1.
8. **Commands, not direct state access.** Typed write access to arbitrary game state would need the engine to understand each game's state and would let a mod break the game's invariants. Facts, tables and commands are integers in and out, by name: the game stays the only author of its state and applies commands with the validation it gives player input.
9. **No signing in this contract.** Hashes give identity and integrity; trust needs keys, revocation and a store. Owner decision 2.
10. **Lowercase-only paths.** Mixed case would make a folder pack behave differently on case-insensitive filesystems than on Linux and in `.lpak`.
11. **Names, not indices, in the ABI.** Indices would orphan every mod whenever a game removed or reordered anything and would force generated constant tables on mod authors; names resolve once at load, so a call costs the same.

## Owner decisions (pending)

1. Downloaded mods on iOS default off with a per-game opt-in (decision 7)?
2. Signed packs later, or never (decision 9)?
3. `mods` off by default in the facade (decision 6)?

## Review notes

- Round 1 (fresh adversarial subagent, verdict "revise"): `Shell` dropped content (rule 16a added); replay consumers listed and given a refusal path (rule 15, lane G); steps table added; `from_json_in`, `unrecorded_in`, `resume_in` and `load_in` added; set-wide and all-mods caps and an instantiation charge added; the runtime pin covers every interpreter crate, a `Config` revision and golden fuel (rule 23); reference types enabled to match Rust's output; the `EnforcedLimits` claim corrected to `strict()`; tampered mod hosts fault (rule 22); logs routed through `TickCtx` (rule 24); `catch_unwind` dropped as a cross-platform divergence; the compile cache made API-independent; commit rules specified; fault text kept out of the hash; the folder walk hardened; names replace indices in the ABI; tests placed where their crates can reach them.
- Round 2 (fresh adversarial subagent, verdict "approve with fixes"): every protected edit listed per step; scan caps, duplicate-import refusal and a charge that counts imports, functions, globals and elements; the shared per-tick budget skips later mods instead of faulting them; name grammar and reserved names for `ModApi`; `wasmparser` approved and pinned for the scan, with a byte-flip proptest; `query` and `repro` `_in` forms and a moment refusal that keeps `MomentRun::from_replay`'s signature; `Shell` keeps its manifest in state, `SaveSlot` relies on `deny_unknown_fields`, mod logs cross `at_seed_tick`; estimates for every step and the larger steps split; mismatched save formats are `Corrupt` and `seek` clears mod logs; `files` counts files only, with a separate `entries` cap for folder walks; a charge past `fuel_per_call` is `Limit`; the `.wasm` comparison ignores custom sections.
- Round 3 (fresh adversarial subagent, verdict "approve with fixes", final round): `SAVE_FORMAT_VERSION` stays 2 with a separate content format, and the one protected save test is listed; an empty `ModHost` writes nothing to the hash and test 19 points at Dodge's committed fixtures; deserializing refuses out-of-range fuel records and zero store values, and budget arithmetic saturates; the `Engine` lives in the per-set cache; derives stated for `Mismatch` and `ContentManifest`; the lock check reads `wasmi`'s own dependency entries; the `Shell` seam matches the real `load_session` and `load`; `content` with no packs is refused; new crates start with plain test files because the gate refuses harness keys in a new member.
