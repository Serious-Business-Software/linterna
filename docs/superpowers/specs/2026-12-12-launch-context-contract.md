# Linterna launch context and game profile contract (E4)

## Purpose and scope

Let a host hand per-session data to a game when a session starts, let the game hand saved data back to the host, and let the host end a session and start a fresh one at safe points. Kat vs Cat needs this for its daily run (the local date), its capability gating (the capability set), its records and settings (the game profile), its "again" button (the entry point) and its session seeds (entropy). The requirements are the E4 row of section 10, and sections 3, 8 and 9, of the Kat vs Cat design (`kat-vs-cat/docs/superpowers/specs/2026-12-11-kat-vs-cat-design.md`).

The contract covers: the launch context type and its validation; how a session stores it and how a replay carries it; the game's hooks for reading the context, for migrating a saved profile, for saving the profile and for ending a session; the host's profile store (atomic writes, unreadable saves set aside, never written by replays); the host's session cycle (when it ends a session and builds the next context); local date and entropy sources per host; and a conformance suite every host runs. It is implemented for the desktop window, iOS and the web player, and specified for the Android host (E2), which does not exist yet.

Outside this contract: reading sensors, microphone permission requests and capability-change inputs (E3, which fills in the capability set this contract defines), the at-title cover and orientation inputs (E1), and cloud sync of the profile (a later provider-agnostic adapter on the same store trait).

## Current path

- A session is a config, a seed and recorded inputs ([session](../../../crates/game/src/session.rs)). `Game::init(config, seed)` builds the first state; a replay ([replay](../../../crates/game/src/replay.rs), `GAME_REPLAY_VERSION` 1) stores `config` as JSON, `seed`, inputs, hashes and events, and `verify` rebuilds the session from `config` and `seed`. `GameReplay` has no `deny_unknown_fields`, and no test builds it as a struct literal.
- Events are `Event { kind: &'static str, id: u32, value: i32 }` ([ctx](../../../crates/game/src/ctx.rs)); they cannot carry a document.
- Achievements and high scores (Q-8) are output only ([game progress](../../../crates/game/src/progress.rs), [runtime progress](../../../crates/runtime/src/progress.rs)): the game emits report events, `ProgressKeeper` records them into a `ProgressStore` (desktop and iOS: the `linterna-progress` save slot through a temporary file and a rename in [saves](../../../crates/runtime/src/saves.rs); web: one `localStorage` key in [web progress](../../../crates/web/src/progress.rs)). An unreadable record is set aside (replacing an older set-aside copy), and a replay's keeper never writes. Nothing feeds saved data back into a session.
- The desktop and iOS host is one runner, `GameRunner` ([game runner](../../../crates/runtime/src/game_runner.rs)), started by `linterna::Play::run` ([facade](../../../crates/linterna/src/lib.rs)) or `app` ([game_cmd](../../../crates/app/src/game_cmd.rs)). It holds one session for the whole process; it marks the next tick `RESUMED` after iOS resumes. The web player ([player](../../../crates/web/src/player.rs)) is a separate runner with its own session and a restart path that rebuilds the session from the default config. The seed is a fixed number (1 by default) on every host.
- The agent tools open sessions through `GameEntry::open(config, seed)` ([registry](../../../crates/agent/src/registry.rs)); the frozen [registry test](../../../crates/agent/tests/registry.rs) builds `GameEntry` as a struct literal, so it cannot gain fields. `load` and `verify` in [engine](../../../crates/agent/src/engine.rs) rebuild from `config` and `seed`, and `verify` refuses any version but 1. `runtime::clip`, `runtime::bug_report` and `app::game_cmd::replay_playback` also rebuild from `config` and `seed`.
- `Shell<G>` ([shell](../../../crates/game/src/shell.rs)) wraps a game and forwards its constants.
- No crate reads the local date. `jiff` 1.0.3 and `getrandom` are in `Cargo.lock` (through `rmcp` and others) but are not approved direct dependencies ([static checks](../../../xtask/src/gate/checks/static_checks.rs) `APPROVED`). `ios_native` may use `objc2-foundation` and unsafe code. A `#[wasm_bindgen] extern "C"` block for JavaScript's `Date` compiles under `forbid(unsafe_code)` for `wasm32-unknown-unknown` (checked with wasm-bindgen 0.2.130 on 2026-12-12).

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `game` | `game::launch`: `LaunchContext`, `LocalDate`, `Capabilities`, `Microphone`, the `PROFILE` and `END_SESSION` event kinds and their `TickCtx` helpers; the new `Game` items; `Session` and `GameReplay` storage of the context; `Shell<G>` forwarding | none |
| `runtime` | `runtime::launch`: `ProfileStore` and its save-slot and memory stores, `HostClock`, `SeedPolicy`, `LaunchDriver`, the desktop clock, `runtime::launch::conformance`; `GameRunner` session cycling; launch-aware `clip`, `bug_report` replay rebuilds | `jiff` (desktop only, not iOS or wasm) |
| `ios_native` | `clock::utc_offset_secs` through `NSTimeZone` | `objc2-foundation` features `NSTimeZone`, `NSDate` |
| `web` | `WebProfile` over `Storage`, the browser clock (JavaScript `Date` and `Math.random`), `Player` session cycling | none |
| `agent` | launch-aware `load` and `verify` (through a new defaulted `DynSession` method, not a `GameEntry` field) | none |
| `app` | launch-aware `replay_playback` | none |
| `linterna` | `Play::capabilities`, entropy seeds for launch games, re-exports | none |
| `xtask` | `jiff` added to `APPROVED` (its own step, merged first) | none |

## Contract seam

Signatures omit visibility, derives and bodies unless they matter.

### `game::launch`

```rust
/// A calendar date in the device's local time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "LocalDateRepr")]          // rejects invalid dates when read
struct LocalDate { year: u16, month: u8, day: u8 }

impl LocalDate {
    fn new(year: u16, month: u8, day: u8) -> Option<LocalDate>;   // year 1..=9999, a real day (leap years)
    fn year(self) -> u16; fn month(self) -> u8; fn day(self) -> u8;
    fn yyyymmdd(self) -> u32;                                       // 2026-12-12 is 20261212
    /// The local date at `unix_secs` (seconds since 1970-01-01 UTC) for a zone `offset_secs` east of UTC.
    /// `None` outside years 1..=9999 or for an offset beyond +-18 hours.
    fn from_unix(unix_secs: i64, offset_secs: i32) -> Option<LocalDate>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
enum Microphone {
    #[default] Absent,   // no microphone the engine can read (also every host until E3)
    NotAsked,
    Denied,
    Granted,
}

/// What the device offers the game, as the host reports it. Touch is always present and not listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
struct Capabilities {
    motion: bool,           // an accelerometer the host reads at E3's rate
    haptic_patterns: bool,  // patterned haptics the host can play
    microphone: Microphone,
}
impl Capabilities {
    fn none() -> Capabilities;                 // the default: all off, microphone Absent
    fn microphone_usable(&self) -> bool;       // microphone == Granted
}

/// Per-session data the host fixes when a session starts. It is stored in the session and its replay.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
struct LaunchContext {
    date: Option<LocalDate>,                 // None where the host cannot tell
    capabilities: Capabilities,
    entry: u32,                              // the game's own entry point; 0 is its default start
    profile: Option<serde_json::Value>,      // the game's saved profile after Game::read_profile, None if none
}
impl LaunchContext {
    /// The profile read as `P`, or `None` without one; a profile that does not match `P` is an error.
    fn profile_as<P: DeserializeOwned>(&self) -> Result<Option<P>, String>;
}

const PROFILE: &str = "profile";          // id 0, value 0
const END_SESSION: &str = "end_session";  // id: the next session's entry point, value 0

impl TickCtx {
    /// Asks the host to save `Game::profile(state)` after this tick.
    fn save_profile(&mut self);
    /// Marks a session boundary: a host that cycles sessions ends this one after this tick and starts a new one
    /// whose context has `entry`. Hosts that do not (headless runs, agent tools, replays) keep stepping this one.
    fn end_session(&mut self, entry: u32);
}
```

### `Game` additions (all defaulted, so every existing game compiles unchanged)

```rust
/// Whether hosts build a launch context, keep the game's profile and cycle its sessions. Off by default.
const LAUNCH_CONTEXT: bool = false;
/// A long background: resuming after at least this many seconds lets the host start a new session at a
/// restartable point. 1800 (30 minutes) by default.
const BACKGROUND_RESTART_SECS: u32 = 1800;
/// Builds the first state with the host's context. By default it ignores the context and calls `init`.
fn init_launched(config: &Self::Config, seed: u32, launch: &LaunchContext) -> Result<Self::State, ConfigError> {
    let _ = launch;
    Self::init(config, seed)
}
/// Turns a saved profile into the current format (migration and validation). An error means the save is
/// unreadable: the host sets it aside and launches with no profile. By default the save is used as it is.
fn read_profile(saved: serde_json::Value) -> Result<serde_json::Value, String> { Ok(saved) }
/// The profile to save after a tick that emitted `PROFILE`. None saves nothing.
fn profile(state: &Self::State) -> Option<serde_json::Value> { None }
/// Whether the host may end the session now and start a fresh one (a date change or a long background).
/// Never true while a run, a permission flow or anything else that must not be cut short is in progress.
fn restartable(state: &Self::State) -> bool { false }
```

`Shell<G>` forwards `LAUNCH_CONTEXT`, `BACKGROUND_RESTART_SECS`, `read_profile`, `profile` (of its inner state) and `restartable` (only while on its own title, and only if the inner game agrees), and `init_launched` builds the inner state with `G::init_launched`.

### `Session` and `GameReplay`

```rust
impl<G: Game> Session<G> {
    fn launched(config: G::Config, seed: u32, launch: LaunchContext, snapshot_every: u32) -> Result<Session<G>, ConfigError>;
    fn from_json_launched(config: serde_json::Value, seed: u32, launch: Option<LaunchContext>, snapshot_every: u32) -> Result<Session<G>, SessionError>;
    /// The session's replay as a new session at tick 0: config, seed and launch context.
    fn from_replay(replay: &GameReplay, snapshot_every: u32) -> Result<Session<G>, SessionError>;
    fn launch(&self) -> Option<&LaunchContext>;
    /// A new session at tick 0 with this session's config and seed and the given context (agent `load`).
    fn relaunched(&self, launch: Option<LaunchContext>) -> Result<Session<G>, SessionError>;
}

const GAME_REPLAY_VERSION: u32 = 1;          // unchanged: a replay without a context
const GAME_REPLAY_LAUNCH_VERSION: u32 = 2;   // a replay with a context
struct GameReplay {
    /* existing fields */
    #[serde(default, skip_serializing_if = "Option::is_none")]
    launch: Option<LaunchContext>,
}
fn supported_version(replay: &GameReplay) -> Result<(), SessionError>;   // 1 without launch, 2 with it
```

### `runtime::launch`

```rust
/// Where a host keeps the game's profile: one JSON document.
trait ProfileStore {
    /// The saved text, None if nothing is saved.
    fn load(&self) -> Result<Option<String>, String>;
    /// Replaces the saved document in one atomic step: a reader sees the old document or the new one, never part.
    fn save(&mut self, json: &str) -> Result<(), String>;
    /// Moves the saved document out of the way under a name no later save or set-aside replaces.
    fn set_aside(&mut self) -> Result<(), String>;
}
const PROFILE_SLOT: &str = "linterna-profile";
impl ProfileStore for SaveSlots;     // desktop and iOS: PROFILE_SLOT through a temporary file, sync and rename
struct MemoryProfile { text: Option<String>, aside: Vec<String>, writes: u32 }   // tests

/// What a host reads from the device for a context.
trait HostClock {
    fn today(&mut self) -> Option<LocalDate>;
    fn entropy(&mut self) -> u32;
}
struct DeviceClock;   // desktop (jiff system zone) and iOS (ios_native offset); entropy from std's RandomState keys mixed with the time

enum SeedPolicy { Fixed(u32), Entropy }

/// The host-side logic every host shares; hosts own the window, the store and the clock.
struct LaunchDriver<S: ProfileStore, C: HostClock> { /* store, clock, profile, pending write, capabilities, seeds, live flag, session date, long-background flag */ }
impl<S: ProfileStore, C: HostClock> LaunchDriver<S, C> {
    /// Loads the profile for live play: a missing save is no profile; text that is not JSON, or that
    /// `G::read_profile` rejects, is set aside and the warning says why.
    fn live<G: Game>(store: S, clock: C, capabilities: Capabilities, seeds: SeedPolicy) -> (Self, Option<String>);
    /// The seed and context for the next session with `entry`. Retries a failed profile write first.
    fn next_launch(&mut self, entry: u32) -> (u32, LaunchContext);
    /// After each live tick: saves the profile if the tick emitted PROFILE; returns the next entry if it
    /// emitted END_SESSION (the last one wins).
    fn after_tick<G: Game>(&mut self, state: &G::State, events: &[Event]) -> Option<u32>;
    /// The app was in the background (or hidden, or unfocused) for this long.
    fn note_background(&mut self, secs: u64, limit: u32);
    /// Whether to start a new session now: the state is restartable and the date changed since the session
    /// started or a long background happened since then.
    fn should_restart<G: Game>(&mut self, state: &G::State) -> bool;
}
```

A replay host builds no driver: it uses the replay's own context, never touches the store, never restarts.

## Fixed rules

1. **Everything per session enters at launch.** A launch context is fixed when its session starts and never changes. `tick` never reads the clock, the date, the device or the store; changes during a session arrive only as recorded inputs (E3).
2. **Stored in the replay.** A session built with a context records it: `record()` writes `launch` and version 2. A session without one writes no `launch` field and version 1, byte for byte as today. `verify`, `from_replay`, the agent's `load` and `verify`, clips, bug reports and replay playback all rebuild with the replay's context. A version 2 replay without `launch`, or version 1 with it, is `SessionError::Version`. Unknown fields inside `launch` are a parse error, so an older engine refuses a newer context instead of ignoring part of it.
3. **One construction path.** A session with a context starts from `init_launched`; without one, from `init`. A game with `LAUNCH_CONTEXT` writes `init` as `init_launched` with `LaunchContext::default()`, so headless runs and agent sessions opened without a context are well defined.
4. **Hosts opt in per game.** Hosts build a context, keep the profile and cycle sessions only for a game with `LAUNCH_CONTEXT` true. For every other game nothing changes: no context, no profile slot, no new replay field, the same fixed seed.
5. **The profile is the game's.** The engine stores a JSON document it does not interpret. Floats are allowed by JSON but a game should keep integers. `read_profile` is the game's migration: every profile format the game ever shipped must read. The context carries the migrated document.
6. **Unreadable saves are set aside, never overwritten.** A save that is not JSON, or that `read_profile` rejects, is moved aside and the session launches with no profile; the warning names the save and the reason. The first aside is `<slot>-unreadable`, later ones `<slot>-unreadable-2`, `-3` and so on: a set-aside never replaces an older set-aside. A store that cannot be read at all (an I/O error, storage blocked) launches with no profile, sets nothing aside and turns saving off for the process, so a temporary failure can never replace a good save with a fresh profile.
7. **Saving.** After a live tick whose events include `PROFILE`, the host calls `G::profile(state)` and, if it is `Some`, writes it whole through `ProfileStore::save` before stepping the next tick. A document over 1 MiB of JSON is not written and is reported. A failed write is reported, kept in memory, and retried at the next save or the next session start.
8. **The next context sees the latest profile.** The host keeps the last profile the game asked to save and builds the next context from it, not from a re-read of the store, so a session always starts from the newest profile even after a failed write. That profile was saved (or its write attempted) before the next context is built.
9. **Replays never write.** Playing a replay, verifying one, clips, bug-report captures, agent tools and headless runs never construct a store write, never set aside and never cycle sessions.
10. **Ending a session.** After a live tick whose events include `END_SESSION`, the host first applies rule 7 for that tick, then ends the session and starts a new one with `next_launch(entry)`. The game must behave the same, from the player's view, whether or not a host acts on the event: a host that does not cycle keeps stepping the old session.
11. **Restarting at rest.** At most once per second of game time, and on the first tick after a resume, the host asks `should_restart`. It is true only when `G::restartable(state)` is true and either the local date differs from the session's context date or a background of at least `BACKGROUND_RESTART_SECS` ended since the session started. The new session's entry is 0. A session whose date is `None` restarts on a date change only once a date becomes known.
12. **Background time.** The background starts when the host loses the foreground (iOS `suspended`, Android `onPause`, a hidden browser document or a gap of more than 5 seconds between animation frames, a desktop window losing focus) and ends when it returns; the host reports its length in whole seconds, measured on a monotonic clock where one exists.
13. **Seeds.** Each new session gets a seed from `SeedPolicy`: `Fixed(n)` gives every session `n`; `Entropy` gives each session a fresh value from `HostClock::entropy`. A game with `LAUNCH_CONTEXT` played through `linterna::play` uses `Entropy` unless `Play::seed` was called. Replays carry the seed.
14. **Dates.** `today` is the device's local calendar date now. Desktop reads the system time zone (jiff; UTC if it cannot be found, with a warning once); iOS adds `NSTimeZone.localTimeZone.secondsFromGMT(for: now)` to the system time; the web uses `new Date()` and `getTimezoneOffset()`; Android uses `TimeZone.getDefault().getOffset(now)`. All go through `LocalDate::from_unix`.
15. **Capabilities by host, until E3.** Every host reports `Capabilities::none()` (microphone `Absent`) until E3 reads sensors and permissions; E3 fills these fields and adds new ones only with serde defaults. The web reports `none()` always (owner decision). Desktop development builds may force any set with `Play::capabilities`.
16. **Per-session runner state resets.** Starting a new session resets what belongs to a session (draw lists, render plans, the tick clock's remainder, end watches, UI focus) and keeps what belongs to the process (the window, audio, bindings, the progress record, toasts, the profile).

## Error behavior

- `LocalDate::new` and `from_unix` return `None` for impossible input; deserializing an invalid date is a parse error naming the date.
- `LaunchContext::profile_as` returns the serde error as text.
- `Session::from_json_launched` and `from_replay` return `SessionError::Config` when `init_launched` fails, and `SessionError::Version` per rule 2.
- `LaunchDriver::live` never fails: it returns no profile and a warning (rule 6). `after_tick` never fails: write errors become warnings kept by the driver (`take_warnings`).
- A host whose new session cannot be built (the config is valid, so only `init_launched` can fail) reports the error and keeps the old session running.

## Android contract (E2 must meet it)

The Android host has no code yet; E2 implements this, and its tests call the same conformance suite:

- `ProfileStore` over a file in `Context.getFilesDir()/saves/linterna-profile.json`, written to a temporary file in the same folder, `fsync`ed, then renamed (`File.renameTo` or `Files.move` with `ATOMIC_MOVE`); set-aside names as in rule 6. Not in the external or cache directories.
- `HostClock::today` from `System.currentTimeMillis()` and `TimeZone.getDefault().getOffset(millis)`; `entropy` from `SecureRandom`.
- Background from `onPause` to `onResume` on `SystemClock.elapsedRealtime()`; a process start is a new session (rule 10 does not survive process death, by the game's design).
- Capabilities `none()` until E3.
- The runner is the shared `GameRunner` (winit's Android backend) unless E2 decides otherwise; either way it embeds `LaunchDriver` and passes `runtime::launch::conformance`.

## Conformance gate

`runtime::launch::conformance` is library code (no test attributes) with one public function per rule, each taking a factory for the host's store and a scripted clock, and panicking with the rule's number on failure. Every host's tests call `conformance::all(make_store)`:

- `crates/runtime/tests/launch_conformance_save_slots.rs` with `SaveSlots` in a temporary folder (desktop and iOS share the store and the runner);
- `crates/web/tests/launch_conformance_web.rs` with `WebProfile` over an in-memory `Storage` (native build);
- Android's tests in E2.

The suite uses a test game, `conformance::Counter`, whose profile counts saves and whose `restartable` and `END_SESSION` are driven by inputs. The checks:

1. A launched session records its context; `verify` and `from_replay` reproduce every hash; a session without a context records version 1 with no `launch` key, equal byte for byte to the parent's output for the same game.
2. Version 2 without `launch` and version 1 with it are refused; an unknown field in `launch` is refused; an invalid date in a replay is refused.
3. With no save, the first context has no profile; after a `PROFILE` tick the store holds `G::profile` exactly, and the next context's profile equals it.
4. Text that is not JSON, and JSON that `read_profile` rejects, are set aside under `-unreadable`, then `-unreadable-2` on a second corruption, never replacing the first; the context has no profile; the warning names the reason.
5. A store whose `load` fails sets nothing aside, never writes, and launches with no profile.
6. A failed write is retried at the next session start; the next context still has the newest profile.
7. A replay host (no driver) writes nothing: the store's write count is unchanged after playing a replay that emits `PROFILE` and `END_SESSION`.
8. `END_SESSION(e)` starts a new session whose context has entry `e` after the profile from that same tick is saved, with a new seed under `Entropy` and the same seed under `Fixed`.
9. A date change restarts only while `restartable`; a run in progress is never restarted, and restarts at the next restartable check.
10. A background shorter than the limit does not restart; one at least the limit restarts at the next restartable check; a background during a run does not restart that run and restarts once it ends in a restartable state.
11. `LocalDate::from_unix` agrees with known dates across leap days, the year boundary, negative offsets, +14 hours and -12 hours.

The rest of each host (that its window calls the driver at the right places) is checked by unit tests of its glue where it can be built headlessly, and on iOS by a simulator run; the report says what was not run.

## Steps and landing order

Each step is at most 300 changed lines of non-test source and gates on its own (`docs/PROCESS.md`).

- **E4-0** `[E4-0] Approve jiff for the desktop clock`: `jiff` in `APPROVED` with an xtask test. Lands first; nothing else depends on it until E4-5.
- **E4-1** `game::launch` types and `LocalDate::from_unix` (rule 14 maths), with the date tests.
- **E4-2** `Game` items, `TickCtx` helpers, `Session` and `GameReplay` storage and versions, `Shell<G>` forwarding (rules 2, 3).
- **E4-3** `runtime::launch` store trait, save-slot and memory stores with never-replacing set-aside (rule 6).
- **E4-4** `LaunchDriver`, `SeedPolicy`, `HostClock`, the conformance suite and its save-slot test (rules 7 to 13).
- **E4-5** `DeviceClock` (desktop jiff, iOS `ios_native` offset, entropy) and `GameRunner` session cycling (rules 12, 16); `linterna::Play::capabilities` and entropy seeds.
- **E4-6** Replay rebuilders: agent `load` and `verify`, `clip`, `bug_report`, `app` playback.
- **E4-7** Web: `WebProfile`, the browser clock, `Player` cycling and the web conformance test.
- **E4-8** Docs: `docs/GUIDE.md` section on launch contexts and profiles; `docs/AGENT-INTERFACE.md` note on version 2 replays.

## Decisions (2026-12-12, my calls)

1. **A separate replay field, not a key inside the game's config.** The config is the game's own schema; mixing host data into it would make every config schema list host fields and would let a config file fake a date. A separate, versioned field keeps old replays byte-identical.
2. **The profile is saved from state, signalled by an event.** Events cannot carry a document, and the game already keeps its own profile copy in state (Kat section 9). `PROFILE` marks when; `Game::profile` says what. The marker is recorded in the replay, so a reviewer sees every save point.
3. **`restartable` is a state function, `END_SESSION` an event.** A level that the host reads from state cannot drift out of step with the game the way paired "at title" and "left title" events can, and a missed "left title" would let a host cut a run short. An explicit end is a one-off command, and as an event it lets hosts that do not cycle carry on naturally.
4. **Opt in with `LAUNCH_CONTEXT`.** Existing games, their replays, their seeds and the agent tools stay exactly as they are.
5. **JSON for the profile.** It is what the save slots and `localStorage` already hold, it is readable in bug reports and replays, and `serde_json`'s default map is ordered, so the stored document is canonical.
6. **No new crate for iOS and the web; `jiff` for desktop.** iOS gets the offset from Foundation in `ios_native` (already allowed unsafe and `objc2-foundation`), and the web from JavaScript `Date` through wasm-bindgen; `jiff` would need a bundled time zone database on the web. On desktop, reading the system zone without a crate means parsing TZif by hand, which `jiff` does well. Entropy needs no crate: std's `RandomState` is seeded from the OS on native targets, and the web uses `Math.random`.
7. **Set-aside never replaces.** The progress record replaces an older set-aside copy; for the profile, which holds every record a player has, two corruptions in a row must not lose the first.
8. **Every host reports no capabilities until E3**, rather than guessing from the device model: a capability means the engine can deliver the sensor, which only E3 makes true.
