# Linterna launch context and game profile contract (E4)

## Purpose and scope

Let a host hand per-session data to a game when a session starts, let the game hand saved data back to the host, and let the host end a session and start a fresh one at safe points. a portrait game needs this for its daily run (the local date), its capability gating (the capability set), its records and settings (the game profile), its "again" button (the entry point) and its session seeds (entropy). The requirements are the E4 row of section 10, and sections 3, 8 and 9, of the a portrait game design (`my-game/docs/superpowers/specs/2026-12-11-my-game-design.md`).

The contract covers: the launch context type and its validation; how a session stores it and how a replay carries it; the game's hooks for reading the context, for migrating a saved profile, for saving the profile and for ending a session; the host's profile store (atomic writes, unreadable saves set aside, never written by replays); the host's session cycle (when it ends a session and builds the next context); local date and entropy sources per host; and a conformance suite every host runs. It is implemented for the desktop window, iOS and the web player, and specified for the Android host (E2), which does not exist yet.

Revised twice on 2026-12-12 after adversarial reviews and approved by the third (shell resets, every session-replacement path, set-aside and load failures, sleep-proof background time, per-game store names, a shared stepping type the conformance suite drives through an inspectable host backing, smaller steps).

Outside this contract: reading sensors, microphone permission requests and capability-change inputs (E3, which fills in the capability set this contract defines), the at-title cover and orientation inputs (E1), and cloud sync of the profile (a later provider-agnostic adapter on the same store trait).

## Current path

- A session is a config, a seed and recorded inputs ([session](../../../crates/game/src/session.rs)). `Game::init(config, seed)` builds the first state; a replay ([replay](../../../crates/game/src/replay.rs), `GAME_REPLAY_VERSION` 1) stores `config` as JSON, `seed`, inputs, hashes and events, and `verify` rebuilds the session from `config` and `seed`. `GameReplay` has no `deny_unknown_fields`, and no test builds it as a struct literal.
- Events are `Event { kind: &'static str, id: u32, value: i32 }` ([ctx](../../../crates/game/src/ctx.rs)); they cannot carry a document.
- Achievements and high scores (Q-8) are output only ([game progress](../../../crates/game/src/progress.rs), [runtime progress](../../../crates/runtime/src/progress.rs)): the game emits report events, `ProgressKeeper` records them into a `ProgressStore` (desktop and iOS: the `linterna-progress` save slot through a temporary file and a rename in [saves](../../../crates/runtime/src/saves.rs); web: one `localStorage` key in [web progress](../../../crates/web/src/progress.rs)). An unreadable record is set aside (replacing an older set-aside copy), and a replay's keeper never writes. Nothing feeds saved data back into a session.
- The desktop and iOS host is one runner, `GameRunner` ([game runner](../../../crates/runtime/src/game_runner.rs)), started by `linterna::Play::run` ([facade](../../../crates/linterna/src/lib.rs)) or `app` ([game_cmd](../../../crates/app/src/game_cmd.rs)). It holds one session for the whole process; it marks the next tick `RESUMED` after iOS resumes. The web player ([player](../../../crates/web/src/player.rs)) is a separate runner with its own session and a restart path that rebuilds the session from the default config. The seed is a fixed number (1 by default) on every host.
- The agent tools open sessions through `GameEntry::open(config, seed)` ([registry](../../../crates/agent/src/registry.rs)); the frozen [registry test](../../../crates/agent/tests/registry.rs) builds `GameEntry` as a struct literal, so it cannot gain fields. `load` and `verify` in [engine](../../../crates/agent/src/engine.rs) rebuild from `config` and `seed`, and `verify` refuses any version but 1. `runtime::clip`, `runtime::bug_report` and `app::game_cmd::replay_playback` also rebuild from `config` and `seed`.
- `Shell<G>` ([shell](../../../crates/game/src/shell.rs)) wraps a game and forwards its constants.
- No crate reads the local date. `jiff` 1.0.3 is in `Cargo.lock` through `rmcp`; it was not an approved direct dependency until E4-0 ([static checks](../../../xtask/src/gate/checks/static_checks.rs) `APPROVED`). `ios_native` may use `objc2-foundation` and unsafe code. A `#[wasm_bindgen] extern "C"` block for JavaScript's `Date` compiles under `forbid(unsafe_code)` for `wasm32-unknown-unknown` (checked with wasm-bindgen 0.2.130 on 2026-12-12).

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `game` | `game::launch`: `LaunchContext`, `LocalDate`, `Capabilities`, `Microphone`, the `PROFILE` and `END_SESSION` event kinds and their `TickCtx` helpers; the new `Game` items; `Session` and `GameReplay` storage of the context | none |
| `runtime` | `runtime::launch`: `ProfileStore` and its save-slot and memory stores, `HostClock`, `SeedPolicy`, `LaunchDriver`, `LiveSession`, the device clock, `runtime::launch::conformance`; `GameRunner` and `ConfigWatch` through `LiveSession`; launch-aware `clip` replay rebuilds | `jiff` under `[target.'cfg(not(any(target_os = "ios", target_arch = "wasm32")))'.dependencies]`, `default-features = false`, features `std`, `tz-system`, `tzdb-zoneinfo`; `Cargo.lock` gains the `runtime -> jiff` edge and, because `tz-system` enables it, `windows-link` in jiff's own dependency list (already locked elsewhere); no new package |
| `ios_native` | `clock::utc_offset_secs` through `NSTimeZone` | `objc2-foundation` features `NSTimeZone`, `NSDate` |
| `web` | `WebProfile` over `Storage`, the browser clock (JavaScript `Date` and `Math.random`), `Player` and its restart through `LiveSession` | none |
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

const PROFILE: &str = "launch.profile";          // id 0, value 0
const END_SESSION: &str = "launch.end_session";  // id: the next session's entry point, value 0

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

`Shell<G>` does not support launch contexts: it keeps every new item at its default (`LAUNCH_CONTEXT` false) and builds its inner game with `G::init` as today. The shell re-initialises its inner game for each new run and restores its start state on quit and replay (`shell.rs` `start_new_run` and `tick_ended`), so a profile kept in the inner state would roll back and a later save would overwrite newer records. A game that needs a launch context draws its own title and menus; a launch game wrapped in a shell runs with no context, no profile and no session cycling.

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
/// Where a host keeps one game's profile: one JSON document.
trait ProfileStore {
    /// The saved document. `Ok(None)` if nothing is saved (an empty value counts as nothing saved);
    /// `Ok(Some(Err(why)))` if something is saved but is not text (invalid UTF-8): unreadable, so it is set aside;
    /// `Err(why)` if the store cannot be read at all.
    fn load(&self) -> Result<Option<Result<String, String>>, String>;
    /// Replaces the saved document in one atomic step: a reader sees the old document or the new one, never part.
    fn save(&mut self, json: &str) -> Result<(), String>;
    /// Moves the saved document out of the way under a name no later save or set-aside replaces.
    fn set_aside(&mut self) -> Result<(), String>;
}
/// The slot name for `game`'s profile: `linterna-profile-` and the name with every byte outside
/// `[A-Za-z0-9_-]` replaced by `_`, so games sharing a saves folder never share a profile.
fn profile_slot(game: &str) -> String;
struct SlotProfile { slots: SaveSlots, slot: String }   // desktop and iOS: temporary file, sync, rename
struct MemoryProfile { text: Option<Vec<u8>>, aside: Vec<Vec<u8>>, writes: u32, fail_load: bool, fail_save: bool, fail_aside: bool }   // tests

/// What a host reads from the device.
trait HostClock {
    fn today(&mut self) -> Option<LocalDate>;
    fn entropy(&mut self) -> u32;
    /// Seconds since 1970 UTC on the wall clock, which keeps counting while the device sleeps.
    fn wall_secs(&mut self) -> i64;
}
struct DeviceClock;   // desktop: jiff's system zone; iOS: ios_native's offset; entropy from std's RandomState keys mixed with the time
struct ScriptedClock { today: Option<LocalDate>, wall: i64, next_entropy: u32 }   // tests and the conformance suite

enum SeedPolicy { Fixed(u32), Entropy }

/// The profile, seeds and capabilities a live host keeps across sessions.
struct LaunchDriver<S: ProfileStore, C: HostClock> { /* store, clock, latest profile, saving on or off, pending write, capabilities, seeds, warnings */ }
impl<S: ProfileStore, C: HostClock> LaunchDriver<S, C> {
    /// Loads the profile (rule 6) and returns the driver with any warning.
    fn live<G: Game>(store: Option<S>, clock: C, capabilities: Capabilities, seeds: SeedPolicy) -> (Self, Option<String>);
    /// The seed and context for the next session with `entry`. Retries a failed profile write first.
    fn next_launch(&mut self, entry: u32) -> (u32, LaunchContext);
    fn take_warnings(&mut self) -> Vec<String>;
}

/// The one session a host is playing, and the only way a host steps it or replaces it.
struct LiveSession<G: Game, S: ProfileStore, C: HostClock> { /* session, config JSON, Option<LaunchDriver>, pending end, background, cycled flag */ }
impl<G: Game, S: ProfileStore, C: HostClock> LiveSession<G, S, C> {
    /// Live play. A launch game passes a driver and starts from `driver.next_launch(0)`; every other game passes
    /// `None` and `seed`, and steps exactly as today (no store is opened, no warning is printed). With a driver,
    /// `seed` is ignored and the driver's `SeedPolicy` decides.
    fn live(config: serde_json::Value, seed: u32, driver: Option<LaunchDriver<S, C>>, snapshot_every: u32) -> Result<Self, SessionError>;
    /// Playback of a recording: this session, no driver; nothing is ever written or replaced.
    fn playback(session: Session<G>) -> Self;
    fn session(&self) -> &Session<G>;
    /// Starts the pending new session, if there is one (an END_SESSION, or a restart that is due), so the host
    /// builds the next tick's inputs (camera, mouse space, UI) against the session that will run it. Returns
    /// whether it started one. `step` calls it too, so calling it is optional but recommended.
    fn begin_tick(&mut self) -> bool;
    /// Steps one tick (rules 7, 10, 11): first starts the pending new session if there is one (from an
    /// END_SESSION or a due restart), then steps, then saves the profile if this tick emitted PROFILE, then
    /// records an END_SESSION. `session().events()` afterwards are this tick's, from the session that ran it.
    fn step(&mut self, inputs: &Inputs) -> StateHash;
    /// Replaces the session with a new one on `config` (the config file reload and the web restart): through
    /// `next_launch(0)` for a launch game, else as today. In playback this is refused.
    fn replace_config(&mut self, config: serde_json::Value) -> Result<(), SessionError>;
    /// The host left the foreground and when it came back (rule 12). A repeated `backgrounded` keeps the first
    /// start; a `foregrounded` without a `backgrounded` does nothing.
    fn backgrounded(&mut self);
    fn foregrounded(&mut self, monotonic_secs: u64);
    /// Whether a new session started since the last call, so the host resets per-session state (rule 16).
    fn take_cycled(&mut self) -> bool;
    fn take_warnings(&mut self) -> Vec<String>;
}
```

A runner names its store and clock types once (`SlotProfile` and `DeviceClock` on desktop and iOS, `WebProfile<LocalStorage>` and `BrowserClock` on the web) and uses them for playback too.

A host in playback uses `LiveSession::playback`: the replay's own context, no store, no restarts.

## Fixed rules

1. **Everything per session enters at launch.** A launch context is fixed when its session starts and never changes. `tick` never reads the clock, the date, the device or the store; changes during a session arrive only as recorded inputs (E3).
2. **Stored in the replay.** A session built with a context records it: `record()` writes `launch` and version 2. A session without one writes no `launch` field and version 1, byte for byte as today. `verify`, `from_replay`, the agent's `load` and `verify`, clips, bug reports and replay playback all rebuild with the replay's context. A version 2 replay without `launch`, or version 1 with it, is `SessionError::Version`. Unknown fields inside `launch` are a parse error, so an older engine refuses a newer context instead of ignoring part of it.
3. **One construction path.** A session with a context starts from `init_launched`; without one, from `init`. A game with `LAUNCH_CONTEXT` writes `init` as `init_launched` with `LaunchContext::default()`, so headless runs and agent sessions opened without a context are well defined.
4. **Hosts opt in per game.** Hosts build a context, keep the profile and cycle sessions only for a game with `LAUNCH_CONTEXT` true. For every other game nothing changes: no context, no profile slot, no new replay field, the same fixed seed, and `LiveSession` steps exactly as the runners do today.
5. **The profile is the game's.** The engine stores a JSON document it does not interpret. Floats are allowed by JSON but a game should keep integers. `read_profile` is the game's migration: every profile format the game ever shipped must read. The context carries the migrated document. A saved or produced `null` is no profile: it is never written, and loading it gives `None`, so a context never holds `Some(null)` (which a replay would read back as `None`).
6. **Unreadable saves are set aside, never overwritten.** A save that is not text, not JSON, or that `read_profile` rejects, is moved aside and the session launches with no profile; the warning names the save and the reason. The first aside is `<slot>-unreadable`, later ones `<slot>-unreadable-2`, `-3` and so on: a set-aside never replaces an older set-aside. If the set-aside itself fails, or the store cannot be read at all (an I/O error, storage blocked), the session launches with no profile and saving is off, so the save on disk is never replaced by a fresh profile. While saving is off because of a failed load, each `next_launch` tries the load again, as long as no game save has happened since the failure: a success takes that profile and turns saving on, and unreadable text goes through the normal set-aside path (saving stays off if that set-aside fails); once the game has saved during the outage, the profile in memory was built without the stored one, so saving stays off for the process and a warning says so (the stored records are kept, this visit's are lost). A host with no store (`Play::progress_saves(None)`, or a platform without one) launches with no profile and saves nothing, with one warning.
7. **Saving.** In `LiveSession::step`, after a tick whose events include `PROFILE`, the driver calls `G::profile(state)` and, unless it is `None` or `null`, keeps it as the latest profile and (while saving is on) writes it whole through `ProfileStore::save` before `step` returns. A document over 1 MiB of JSON still becomes the latest profile for the next context but is not written, and is reported. A failed write is reported and retried at the next save or the next session start. The write is synchronous on the host's thread; a profile is small and saved only at result cards and settings changes, so this is accepted.
8. **The next context sees the latest profile.** The driver builds every context from the latest profile, not from a re-read of the store, so a session always starts from the newest profile even after a failed or skipped write. Its write was attempted before the next context is built, because both happen in `step` in that order.
9. **Replays never write.** Playback hosts (`LiveSession::playback`), `verify`, clips, bug-report captures, agent tools and headless runs never construct a store, never set aside and never cycle sessions.
10. **Ending a session.** A tick whose events include `END_SESSION` is the last tick of its session: rule 7 runs for it, then the next `step` starts a new session from `next_launch(entry)` and steps that session's tick 0. When a tick emits several, the last one's entry is used. The game must behave the same, from the player's view, whether or not a host acts on the event: a host that does not cycle keeps stepping the old session.
11. **Restarting at rest.** Before each step where at least one second of game time (`G::TICK_RATE` ticks) has passed since the last check, and before the first step after a return to the foreground, `LiveSession` checks: when `G::restartable(state)` is true and either `today()` differs from the session's context date or a long background ended since the session started, it starts a new session with entry 0 before stepping. While the state is not restartable nothing happens, and the check repeats every second, so a run that crosses midnight or a long background keeps its session and the restart happens at the first restartable second afterwards. A session whose date is `None` restarts on a date change only once a date becomes known.
12. **Background time counts sleep.** The background starts when the host loses the foreground (iOS `suspended`, Android `onPause`, the web document hidden or the window blurred, a desktop window losing focus) and ends when it returns (resumed, `onResume`, visible and focused again). Its length is the larger of the wall-clock difference (`HostClock::wall_secs`, which keeps counting while a device sleeps; a negative difference counts as zero) and the monotonic time the host measured, so neither a suspended monotonic clock (Apple's `Instant` stops during sleep) nor a wall clock set backwards hides a long background. It is long when it reaches `G::BACKGROUND_RESTART_SECS`.
13. **Seeds.** Each new session gets a seed from `SeedPolicy`: `Fixed(n)` gives every session `n`; `Entropy` gives each session a fresh value from `HostClock::entropy`. A launch game uses `Entropy` unless a seed is set explicitly with `Play::seed` (desktop and iOS); the web player always uses `Entropy` for a launch game, and its `seed` argument keeps applying to every other game. `app play` (the development tool) uses `Fixed(--seed)`, so its runs reproduce, and opens the profile only on live play, never for `--replay` or `--shell`. Replays carry the seed.
14. **Dates.** `today` is the device's local calendar date now. Desktop reads the system time zone through jiff (UTC if it cannot be found, with a warning once); iOS adds `NSTimeZone.localTimeZone.secondsFromGMTForDate(now)` to the system time; the web uses `Date.now()` and `getTimezoneOffset()`; Android uses `System.currentTimeMillis()` and `TimeZone.getDefault().getOffset(millis)`. All go through `LocalDate::from_unix`.
15. **Capabilities by host, until E3.** Every host reports `Capabilities::none()` (microphone `Absent`) until E3 reads sensors and permissions; E3 fills these fields, folds states the OS has beyond these four (iOS "restricted", an inactive built-in microphone) into `Denied` or `Absent`, and adds new fields only with serde defaults. The web reports `none()` always (owner decision). Desktop development builds may force any set with `Play::capabilities` (the Kat design's "through the config" becomes this builder call).
16. **Per-session runner state resets.** Runners call `begin_tick` before building each tick's inputs. When `take_cycled` is true the runner resets what belongs to a session (draw lists, render plans, the tick clock's remainder, end watches, UI focus and captured fields) and keeps what belongs to the process (the window, audio, bindings, the progress record, toasts). The remaining ticks of the frame go to the new session.
17. **Every session replacement goes through `LiveSession`.** The paths that replace a session today are the desktop config-file reload (`ConfigWatch::poll` in `GameRunner::frame`) and the web `restart(sets)`; both call `LiveSession::replace_config`, so a launch game gets a fresh context with the latest profile, and never a context-less session that would save an empty profile. No other code in a runner assigns its session.
18. **Where profiles live.** Desktop and iOS: the slot `profile_slot(G::NAME)` in the runner's save folder (`linterna::Play`: `saves` in `data_dir(G::NAME)` unless `progress_saves` changes it; `app`: the `saves` folder beside the config, shared by in-repo games, which the per-game slot name keeps apart). Web: the `localStorage` key `linterna.profile.<G::NAME>`, set aside under `linterna.profile.<G::NAME>.unreadable`, `.unreadable-2` and so on; an empty value is nothing saved, and a set-aside writes the copy first and empties the key only if the copy succeeded (a quota failure is a failed set-aside, rule 6). Android: as specified below.
19. **One writer.** Two processes or browser tabs playing the same game each keep their own latest profile, and the last write wins. This is accepted: a phone runs one copy, and the web build is one tab in practice.

## Error behavior

- `LocalDate::new` and `from_unix` return `None` for impossible input; deserializing an invalid date is a parse error naming the date.
- `LaunchContext::profile_as` returns the serde error as text.
- `Session::from_json_launched` and `from_replay` return `SessionError::Config` when `init_launched` fails, and `SessionError::Version` per rule 2.
- `LaunchDriver::live` never fails: it returns no profile and a warning (rule 6). `LiveSession::step` never fails: write errors become warnings (`take_warnings`), which runners print.
- When a new session cannot be built (only `init_launched` can fail, on a config that already loaded), `LiveSession` keeps the old session, drops the pending end, and reports a warning; a failed `replace_config` returns the error and keeps the old session.

## Android contract (E2 must meet it)

The Android host has no code yet; E2 implements this, and its tests call the same conformance suite:

- A `ProfileStore` over a file in `Context.getFilesDir()/saves/`, named by `profile_slot(G::NAME)` with `.json`, written to a temporary file in the same folder, `fsync`ed, then renamed (`File.renameTo` or `Files.move` with `ATOMIC_MOVE`); set-aside names as in rule 6. Not in the external or cache directories.
- `HostClock::today` from `System.currentTimeMillis()` and `TimeZone.getDefault().getOffset(millis)`; `wall_secs` from `System.currentTimeMillis()`; `entropy` from `SecureRandom`.
- Background from `onPause` to `onResume`, with the monotonic time from `SystemClock.elapsedRealtime()` (which counts deep sleep). A process start is a new session.
- Capabilities `none()` until E3.
- The runner steps and replaces its session only through `LiveSession` (rule 17) and resets per-session state on `take_cycled` (rule 16); whether it is the shared `GameRunner` on winit's Android backend is E2's decision.

## Conformance gate

`runtime::launch::conformance` is library code (no test attributes). Each host's test implements one trait over its real store type and a backing it can inspect and damage, and calls `conformance::all(&mut host)`:

```rust
trait ConformanceHost {
    type Store: ProfileStore;
    /// A store over the host's backing, as the runner would open it for `game`. Several stores opened in a row
    /// share the same backing (a reopen after a session ends sees what the last one wrote).
    fn open(&mut self, game: &str) -> Self::Store;
    /// Empties the backing and clears any fault.
    fn reset(&mut self);
    /// The saved bytes for `game`, or `None`.
    fn raw(&self, game: &str) -> Option<Vec<u8>>;
    /// Writes these bytes as `game`'s save, bypassing the store (to damage it, including bytes that are not text).
    fn put_raw(&mut self, game: &str, bytes: &[u8]);
    /// The set-aside copies for `game`, in the order of their names (`-unreadable`, `-unreadable-2`, ...).
    fn asides(&self, game: &str) -> Vec<Vec<u8>>;
    /// Makes the backing fail from now on.
    fn fault(&mut self, fault: Fault);   // None, FailLoad, FailSave, FailAside
}
```

Fault injection per host: for `SlotProfile`, `FailLoad` moves the slot file to one side and puts a directory of the same name in its place (reading it is an error other than not found), and `fault(None)` and `reset` put the file back; and `FailSave` and `FailAside` make the saves folder read-only (the gate runs tests as an unprivileged user, so permissions hold; this does not inject on Windows, which is not a gate platform). A driver that wrongly writes during a load outage would fail on a directory anyway, so the E4-4a tests over `MemoryProfile` (load failing, saves succeeding) are what catch that; for the web store, the test's in-memory `Storage` fails `get` or `set` on demand. The suite supplies a `ScriptedClock`, plays a test game (`conformance::Counter`, whose profile counts saves and whose `restartable`, `PROFILE` and `END_SESSION` are driven by input buttons) through `LiveSession` exactly as runners do (`begin_tick`, build inputs, `step`), and panics with the check's number and what differed. Every host's tests call it:

- `crates/runtime/tests/launch_conformance_slots.rs` with `SlotProfile` in a temporary folder (desktop and iOS share the store, `LiveSession` and `GameRunner`);
- `crates/web/tests/launch_conformance_web.rs` with `WebProfile` over an in-memory `Storage` (native build);
- Android's tests in E2.

The checks, all through `LiveSession`:

1. With no save, the first context has no profile; after a `PROFILE` tick the store holds `G::profile` exactly, before `step` returns.
2. `END_SESSION(e)` on tick `t`: the store holds that tick's profile, `session().events()` still shows tick `t`'s events, the next `step` runs tick 0 of a new session whose context has entry `e` and the latest profile, with a new seed under `Entropy` and the same seed under `Fixed`, and `take_cycled` is true exactly once.
3. A date change starts a new session only while restartable: during a run nothing happens; at the first restartable second after the run ends, a new session starts with entry 0 and the new date.
4. A background shorter than the limit does nothing; one at least the limit (by wall clock while the monotonic time is near zero, and by monotonic time while the wall clock went backwards) starts a new session at the first restartable check; a background during a run starts nothing until the run ends.
5. Not text, not JSON, and JSON that `read_profile` rejects are set aside under `-unreadable`, then `-unreadable-2` on a second corruption, never replacing the first; the context has no profile; the warning names the reason; a later save writes normally.
6. `FailLoad` and `FailAside` launch with no profile and never write, however many `PROFILE` ticks follow; the saved bytes are unchanged. After `FailLoad` clears, the next session start loads the stored profile if the game has not saved meanwhile, and keeps saving off (with a warning) if it has.
7. `FailSave`: the write is reported, the next context still has the newest profile, and the write is retried at the next session start.
8. A `null` profile is never written and loads as no profile; a profile over 1 MiB is not written but reaches the next context.
9. `LiveSession::playback` of a recorded session that emits `PROFILE` and `END_SESSION`, with a different profile saved in the backing: the saved bytes are unchanged, no new session starts, and every hash matches the recording.
10. `replace_config` on a launch game gives a fresh context with the latest profile; in playback it is refused.
11. A non-launch game through `LiveSession::live` with no driver steps to the same hashes and the same replay bytes as a bare `Session` with the same seed, and the backing stays empty.
12. `begin_tick` after an `END_SESSION` tick starts the new session before inputs are built; a second call does nothing; `backgrounded` twice keeps the first start and an unpaired `foregrounded` does nothing.

Game-level tests, in `game`: a launched session records its context and `verify` and `from_replay` reproduce every hash; a context-less session records version 1 with no `launch` key; version 2 without `launch`, version 1 with it, an unknown field in `launch` and an invalid date are refused; `LocalDate::from_unix` agrees with known dates across leap days, the year boundary and offsets from -12 to +14 hours.

Host glue, which the suite cannot drive (a window and an event loop): each runner holds a `LiveSession` and calls only `step`, `replace_config`, `backgrounded`, `foregrounded` and `take_cycled`, with no other assignment to its session (rule 17), so the review checks that by reading the diff; `GameRunner`'s per-session reset is one function, `reset_session_state`, and the web player's is `Player::reset_session_state`. The desktop clock is tested against `jiff` directly with `TZ` set (`crates/runtime/tests/launch_device_clock.rs`); the iOS offset and the web clock cannot run in the gate and are checked by hand on the iOS simulator and in a browser, and the step's LOG entry says so.

## Steps and landing order

Each step is at most 300 changed lines of non-test source and gates on its own (`docs/PROCESS.md`).

- **E4-0** `[E4-0] Approve jiff for the desktop clock`: `jiff` in `APPROVED` with `xtask/tests/gate_approves_jiff.rs`. Lands first.
- **E4-1** `game::launch` types and `LocalDate::from_unix`, with the date tests.
- **E4-2** `Game` items, `TickCtx` helpers, `Session` and `GameReplay` storage and versions (rules 2, 3, 5).
- **E4-3** `runtime::launch` store trait, `profile_slot`, `SlotProfile` and `MemoryProfile` with never-replacing set-aside (rules 6, 18).
- **E4-4a** `HostClock`, `ScriptedClock`, `SeedPolicy` and `LaunchDriver` (rules 6 to 8, 13), with tests over `MemoryProfile`.
- **E4-4b** `LiveSession` (rules 9 to 12, 17), with tests over `MemoryProfile`.
- **E4-5a** `runtime::launch::conformance`: `ConformanceHost`, `Fault`, `Counter` and the store checks (1, 5 to 8), with the `SlotProfile` test.
- **E4-5b** The session checks (2 to 4, 9 to 12).
- **E4-6** `DeviceClock` (desktop jiff, iOS `ios_native` offset, entropy) and its desktop test.
- **E4-7** `GameRunner` and `ConfigWatch` through `LiveSession` (rules 12, 16, 17); `linterna::Play::capabilities` and entropy seeds.
- **E4-8** Replay rebuilders: agent `load` and `verify`, `clip`, `app` playback.
- **E4-9** Web: `WebProfile`, the browser clock, `Player` through `LiveSession`, and the web conformance test.
- **E4-10** Docs: `docs/GUIDE.md` section on launch contexts and profiles; `docs/AGENT-INTERFACE.md` note on version 2 replays.

## Decisions (2026-12-12, my calls)

1. **A separate replay field, not a key inside the game's config.** The config is the game's own schema; mixing host data into it would make every config schema list host fields and would let a config file fake a date. A separate, versioned field keeps old replays byte-identical.
2. **The profile is saved from state, signalled by an event.** Events cannot carry a document, and the game already keeps its own profile copy in state (Kat section 9). `PROFILE` marks when; `Game::profile` says what. The marker is recorded in the replay, so a reviewer sees every save point.
3. **`restartable` is a state function, `END_SESSION` an event.** A level that the host reads from state cannot drift out of step with the game the way paired "at title" and "left title" events can, and a missed "left title" would let a host cut a run short. An explicit end is a one-off command, and as an event it lets hosts that do not cycle carry on naturally.
4. **Opt in with `LAUNCH_CONTEXT`.** Existing games, their replays, their seeds and the agent tools stay exactly as they are.
5. **JSON for the profile.** It is what the save slots and `localStorage` already hold, it is readable in bug reports and replays, and `serde_json`'s default map is ordered, so the stored document is canonical.
6. **No new crate for iOS and the web; `jiff` for desktop.** iOS gets the offset from Foundation in `ios_native` (already allowed unsafe and `objc2-foundation`), and the web from JavaScript `Date` through wasm-bindgen; `jiff` would need a bundled time zone database on the web. On desktop, reading the system zone without a crate means parsing TZif by hand, which `jiff` does well. Entropy needs no crate: std's `RandomState` is seeded from the OS on native targets, and the web uses `Math.random`.
7. **Set-aside never replaces.** The progress record replaces an older set-aside copy; for the profile, which holds every record a player has, two corruptions in a row must not lose the first.
8. **Every host reports no capabilities until E3**, rather than guessing from the device model: a capability means the engine can deliver the sensor, which only E3 makes true.
9. **No launch contexts under `Shell<G>`.** The shell re-creates and restores its inner game within one session, which would roll a profile back; teaching it to carry the profile across would add a second profile path for a feature no planned launch game uses.
10. **One stepping type for every host.** The orderings that can lose data (save before cycle, which session runs the next tick, playback never writing, replacements always relaunching) live in `LiveSession`, which the conformance suite drives directly, instead of in each runner's event loop.
11. **Queued, not in E4:** an optional `launch` argument for the agent tools' `open` (today an agent reaches a context only by loading a replay), and a generation check for two writers.

## Revision 3 (2026-12-14): progress saves in launch games (LS)

Progress saves (SV, `game::save`) came after this contract. Today a save keeps no launch context, so `LiveSession::load` refuses any save in a game with a launch driver (the window shows the refusal as a toast), and even if it took one, rule 11 would restart the context-less session at the first restartable second (its date is `None`, the device's is not). This revision makes saves of launch games load. Revised once after an adversarial review (format version, a safe default for the profile hook, what the host's profile is, no restart change, no profile in the saved context, capabilities, newer contexts, the toast text), then approved.

### What exists (checked 2026-12-14 on `develop` cfb3b0df)

- `SaveFile` (`crates/game/src/save.rs`, `SAVE_FORMAT_VERSION` 1) holds config, seed, tick, state, hash and label; `into_session` calls `Session::resume(config, seed, tick, state, every)`, which validates the config through `Session::from_json` (so `G::init`, which a launch game writes as `init_launched` with the default context) and then puts the saved state in. The session has no context. A resumed session records no replay (`try_record` is `SessionError::Resumed`).
- The frozen `crates/game/tests/save_files.rs` asserts that a save carries `SAVE_FORMAT_VERSION` and that version `SAVE_FORMAT_VERSION + 1` is `NewerFormat`.
- `LiveSession::load` (`crates/runtime/src/launch/live.rs`) refuses in playback or when a driver is present; otherwise it takes the session and its config and seed for later restarts. It is the only caller of `load`; `GameRunner::replace_session` calls it, and `run_saves` maps a refusal to `SaveError::Config`, which the toast (`short_reason` in `crates/runtime/src/game_saves.rs`, an exhaustive match) shows as "The save in <slot> is too old for this version".
- A tick reads only the state, the inputs and `TickCtx::new(seed, tick)`; the context is read only by `init_launched`. So a resumed session's hashes never depend on its context; only the host's decisions (rule 11) and `Session::launch` do.
- The game keeps its own copy of the profile in its state (decision 2), and the driver writes `G::profile(state)` after each `PROFILE` tick (rule 7). The driver knows its latest profile and whether the stored one could be read (`Saving::LoadFailed`, `AsideFailed`).

### Changes

1. **Save format version 2.** `SaveFile` gains `launch: Option<LaunchContext>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`), and `SAVE_FORMAT_VERSION` becomes 2: every new save is written as version 2, and version 1 and 2 both read. An older engine refuses every new save with `NewerFormat` (it would otherwise drop the context it does not know). A save without `launch` stays the same document apart from the version number. Version 1 with a `launch` key is `SaveError::Corrupt` naming the mismatch.
2. **The saved context has no profile.** `launch` is the session's context with `profile: None`: the profile is in the state already (the game's copy), a later session's context comes from the driver, and no tick reads the context. Keeping it would double a save's size, go around the 1 MiB profile limit (and a cloud server's size limit), and keep a document in a profile format that `read_profile` never migrates. So a loaded session's `launch()` has the saved date, capabilities and entry, and no profile.
3. **A newer context is a newer format.** `LaunchContext` and `Capabilities` are `deny_unknown_fields`, so an older engine reading a context with a field it does not know fails. New fixed rule 2a: a change to `LaunchContext` or `Capabilities` that adds a field (E3's capability fields, for example) also raises `SAVE_FORMAT_VERSION` and the replay version, so older engines report `NewerFormat` and `SessionError::Version` instead of damage.
4. **Resuming with a context.** `Session::resume_launched(config, seed, tick, state, launch: Option<LaunchContext>, every)` is `resume` with the context kept (its profile dropped, so a context always has none here, and settled through JSON as `build` settles one); `resume` is `resume_launched(.., None, ..)`. The config is validated as today, through `from_json` (`G::init`); `init_launched` never runs with the saved context. `into_session` passes the save's context.
5. **The host's profile wins.** A save holds the game's profile copy as it was when saved, possibly on another device (profiles do not sync); the player's records since are in the host's latest profile. Writing `G::profile(state)` from the loaded state at the next `PROFILE` tick would put the save's records over the host's (the hazard of decision 9). New in `game::launch`:

   ```rust
   /// What a live host knows of the game's profile when a save is loaded into it.
   enum HostProfile<'a> {
       /// The host's latest profile: it wins over the copy in the save, whatever device made the save.
       Latest(&'a serde_json::Value),
       /// The host has no profile: nothing was ever saved, it was set aside as unreadable, or the host has no store.
       Empty,
       /// The host could not read its stored profile (rule 6), so the player's records are unknown; saving is off
       /// until a later load succeeds, so nothing the game keeps is written meanwhile.
       Unknown,
   }
   ```

   and a defaulted `Game` item:

   ```rust
   /// A save is being loaded into a live host. A game that keeps a copy of its profile in its state replaces that
   /// copy here with the host's (`Latest`), clears it (`Empty`), or keeps the save's (`Unknown`), so a later
   /// `PROFILE` tick never writes the save's older records over the player's. An error refuses the load. By
   /// default every load is refused, since only launch games reach this and the engine cannot tell whether a
   /// state holds a profile copy; a launch game without one writes `Ok(())`.
   fn adopt_profile(state: &mut Self::State, host: HostProfile<'_>) -> Result<(), String>;
   ```

   `LaunchDriver::host_profile()` gives `Latest` when it holds a latest profile, `Unknown` when it holds none because the stored one could not be read or set aside (`LoadFailed`, `AsideFailed`), and `Empty` otherwise (`On` with nothing stored or after a set-aside or `reject_profile`, and `NoStore`). `Shell<G>` keeps the default (it never has a driver).
6. **Loading in a live host.** `LiveSession::load(session)`:
   - in playback: refused, as today;
   - without a driver: as today, whether or not the session has a context (a game that dropped `LAUNCH_CONTEXT` still loads its saves; the context is inert);
   - with a driver and a session without a context (a version 1 save, or one made by a headless tool): refused with `SessionError::Config("this save has no launch context, and this game needs one: it was made before saves kept the context, or outside a live host")`, keeping the running session;
   - with a driver and a context: `G::adopt_profile` runs on the session's state through `Session::with_state` (which records `edited_at` and makes the state the session's one snapshot) with `driver.host_profile()`; an error refuses the load with that reason, keeping the running session; otherwise the session replaces the running one, its config becomes the config of later sessions (as without a driver), seeds stay with the driver's `SeedPolicy`, the pending end, the restart counter, the resume check and the long-background flag are cleared, and `take_cycled` is true once. The load reads and writes nothing in the store.
   Rule 11 is unchanged: it compares `today()` with the loaded context's date. A save from today plays on; a save from an earlier day plays on while it is not restartable (a run in progress) and restarts into today at the first restartable second, as a session left open overnight does. Everything a player keeps across sessions is in the profile, which the restart keeps.
7. **Capabilities after a load.** The loaded session keeps the saved context's capabilities, which may differ from this device's (a save from another device through the cloud). Until E3 every host reports `Capabilities::none()`, so they never differ. E3 obligation: after a load whose saved capabilities differ from the host's, the host sends E3's capability-change inputs at the loaded session's first tick, as it does when a capability changes during a session.
8. **The refusal reaches the toast.** `SaveError` gains `Refused(String)` ("the save cannot be loaded here: {0}"); `GameRunner` maps a `LiveSession::load` error to it, and `short_reason` gains the arm `Refused(why) => why` (the reason, which names the problem in plain words). `SaveError` is a public exhaustive enum re-exported by `linterna`, so the variant breaks exhaustive matches downstream; it ships in a minor release (0.x).

### Determinism

The loaded session steps from the saved state, tick and seed exactly as before, so when `adopt_profile` leaves the state alone (no profile, or a profile equal to the copy in the save) every hash after the load equals the original run's at the same tick and inputs, and the original launched session's replay still verifies (`verify`, with its version 2 context). A resumed session still records no replay (`try_record` stays `Resumed`). When `adopt_profile` changes the state, the loaded session is a new branch from that state (`edited_at` is set whenever the hook ran, changed or not); it is deterministic from it, and nothing claims it equals the original run.

### Guide

`docs/GUIDE.md` gains: a launch game that keeps a profile and implements `SaveGame` writes `adopt_profile`; and `SaveGame::QUICK_SAVE_KEYS` defaults to true, so a daily-run game that must not be replayed from a save sets it to false and keeps its `SLOTS` away from the daily; a save made at rest on an earlier day shows "Loaded" and then restarts into today at the first restartable second (rule 11), which is intended. The release notes say that every new save is version 2, so a device still on 0.7 reports new saves as made by a newer Linterna (and cloud sync of that slot waits until it updates; nothing is lost).

### Tests

- `game` (`crates/game/tests/save_launch.rs`): a launched session saved and loaded is version 2 with its context and no profile in it, `launch()` equals the original's without the profile, and every hash after the load equals the original run's; the original's replay verifies; a context-less session's save is version 2 with no `launch` key; a version 1 document with `launch` is `Corrupt`; a version 1 save (without `launch`) still loads; `resume_launched` never calls `init_launched` with the saved context (a game whose `init_launched` panics on a saved date loads); the default `adopt_profile` refuses. The frozen `save_files.rs` keeps passing unchanged (it reads the constant).
- `runtime` (`crates/runtime/tests/launch_load_saves.rs`): with a driver, a version 2 session loads; a game whose `adopt_profile` takes `Latest` writes the driver's newer profile at the next `PROFILE` tick, not the saved one; a game with the default hook is refused with its reason and nothing is written; a context-less session is refused with the message above and the old session keeps stepping; with the store failing to load (`Unknown`), a load and a `PROFILE` tick write nothing and leave a warning; a save from today plays on past the first restart check, and a mid-run save from an earlier day restarts at the first restartable second after the run ends; `SaveError::Refused` shows its reason through `short_reason`. Without a driver nothing changes (the existing E4-4b and SV tests keep passing).

### Steps

- **LS-1** (`game`): `SaveFile.launch`, version 2, `Session::resume_launched`, `HostProfile`, `Game::adopt_profile`, `SaveError::Refused` (and its `short_reason` arm, since the match is exhaustive). Test `crates/game/tests/save_launch.rs`.
- **LS-2** (`runtime`): `LaunchDriver::host_profile`, `LiveSession::load` for launch games, the runner's mapping to `Refused`; `docs/GUIDE.md`. Test `crates/runtime/tests/launch_load_saves.rs`.

Neither test file is gated on a feature, so neither relies on GF.
