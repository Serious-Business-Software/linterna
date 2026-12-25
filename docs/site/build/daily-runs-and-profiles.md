---
title: "Daily runs, saved profiles and fresh sessions"
weight: 220
description: "How a game starts each session from a launch context (local date, device capabilities, entry point and a saved profile): LAUNCH_CONTEXT, init_launched, profiles, end_session and restarts."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers launch contexts. A game can start each session from what the device knows at launch: today's local date (for a daily run), the features the device has, which entry point the player chose, and the game's own saved profile (records, unlocks, settings), plus which of its save slots hold a save. Set `LAUNCH_CONTEXT` and the window, the iPhone and iPad app and the web player hand the game a `LaunchContext` when a session starts. The context is stored in the replay, so a replay, `verify`, a clip or a bug report runs exactly as the session did. `tick` never reads the clock or the device: anything that changes during a session arrives as input.

```rust,fragment
use linterna::game::launch::{LaunchContext, Microphone};

#[derive(Clone, Default, Serialize, Deserialize)]
struct Profile {
    best: u32,
    daily_done: u32, // yyyymmdd of the last daily run finished
}

const NORMAL: u32 = 0; // entry points; the host starts a new session with 0
const DAILY: u32 = 1;

impl Game for CoinRush {
    // ...
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &Config, seed: u32) -> Result<State, ConfigError> {
        Self::init_launched(config, seed, &LaunchContext::default())
    }

    // Every profile this game ever shipped must read here; anything else is refused, and the host sets it aside.
    fn read_profile(saved: serde_json::Value) -> Result<serde_json::Value, String> {
        let profile: Profile = serde_json::from_value(saved).map_err(|e| e.to_string())?;
        serde_json::to_value(profile).map_err(|e| e.to_string())
    }

    fn init_launched(config: &Config, seed: u32, launch: &LaunchContext) -> Result<State, ConfigError> {
        // `read_profile` already checked it, so a profile that does not read here is an error, never a default:
        // a default would be saved over the player's records.
        let profile: Profile = launch
            .profile_as()
            .map_err(|problem| ConfigError::Invalid { field: "profile".into(), problem })?
            .unwrap_or_default();
        let today = launch.date.map_or(0, |d| d.yyyymmdd());
        // A daily run seeds from the date, so every player gets the same course that day.
        let course_seed = if launch.entry == DAILY { today } else { seed };
        Ok(State::new(config, course_seed, profile, launch.capabilities.microphone == Microphone::Granted))
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        if state.run_just_ended {
            state.profile.best = state.profile.best.max(state.coins);
            ctx.save_profile(); // the host saves `profile(state)` before the next tick
        }
        if state.picked_daily_on_title {
            ctx.end_session(DAILY); // the next tick is tick 0 of a new session with entry DAILY
        }
    }

    fn profile(state: &State) -> Option<serde_json::Value> {
        serde_json::to_value(&state.profile).ok()
    }

    fn restartable(state: &State) -> bool {
        state.on_title_screen // never true during a run
    }
}
```

The profile is a JSON document the engine keeps but never reads. `ctx.save_profile()` marks the tick; after it the host calls `profile(state)` and writes the whole document (atomically) before the next tick. A document over 1 MiB (1,048,576 bytes) is not written, and the host only prints a warning, so keep profiles small. `read_profile(saved)` runs on the document as loaded and is where a game checks it and migrates older formats: every format the game ever shipped must read, and anything else should be refused there. A saved profile that is not JSON, or that `read_profile` rejects, is moved aside, never overwritten, and the session starts with none. If `init_launched` still fails on a profile, the host starts the session without it and moves the saved copy aside too (and saves nothing if it cannot), so a bad save never stops the game from starting or gets overwritten. Never fall back to a default profile inside `init_launched`: the first save would replace the player's records. A `null` profile means none.

`ctx.end_session(entry)` ends the session after this tick: the host saves first, then starts a new session with that entry, today's date, the latest profile and a new seed. The game must make sense when a host keeps playing the same session instead (the agent tools and headless runs do). The host also starts a new session with entry 0 by itself when the date changes or after a background of at least `BACKGROUND_RESTART_SECS` (30 minutes by default, counting device sleep), but only while `restartable(state)` is true, so a run in progress is never cut short: it restarts at the first restartable moment after the run ends. `restartable` is `false` unless the game overrides it, so a game that does not never restarts by itself. The host checks about once a second of game time, and once when the game comes back to the foreground.

A link can start the first session at an entry point. Name the entries a host may start at in `LAUNCH_ENTRIES` (entry 0 needs no name):

```rust,fragment
const LAUNCH_ENTRIES: &'static [(&'static str, u32)] = &[("daily", DAILY)];
```

A web page then starts the game with `start_at_entry` instead of `start`, passing the name, for example from its address (`play.html?entry=daily`):

```js
import init, { start, start_at_entry } from "./linterna_web.js";
await init();
const entry = new URLSearchParams(location.search).get("entry");
if (entry) start_at_entry("game", "coin-rush", seed, [], entry);
else start("game", "coin-rush", seed, []);
```

The name is checked against `LAUNCH_ENTRIES` before anything starts: an unknown name, or any entry for a game without `LAUNCH_CONTEXT`, throws an error that lists the valid names (`web::launch_entry(game, name)` gives the same answer, and `linterna::game::launch::entry_named::<G>(name)` for a type). The entry is in the first session's launch context, so its replay holds it; sessions after it start as usual (entry 0 after a date change or a long background, or whatever `end_session` names).

Each new session gets a fresh seed from the device, unless `linterna::play(config).seed(n)` sets one (then every session gets `n`); `linterna play` keeps its `--seed`. Capabilities are `Capabilities::none()` (no motion, no haptic patterns, microphone `Absent`) at this version, on a phone too: a game with `Game::MOTION` looks at `Inputs::motion` instead; `linterna::play(config).capabilities(caps)` tells the game a set for trying its paths on a development machine. The web always reports none. The date comes from the device's own time zone (the system zone on desktop, falling back to UTC with a warning if it is unknown, the Settings zone on iOS), and `launch.date` is `None` where the host cannot tell, so handle that case.

The profile lives beside the achievements: the file `saves/linterna-profile-<name>.json` in the game's data folder (see [Saves](saves.md#where-saves-live); `<name>` is the game's name with anything but letters, digits, `_` and `-` replaced by `_`; `progress_saves` moves it and `None` keeps nothing), in a `saves` folder beside the config for `linterna play`, and `localStorage` under `linterna.profile.<name>` on the web. Set-aside copies are kept, never replaced: in `localStorage` they accumulate under `linterna.profile.<name>.unreadable`, `.unreadable-2` and so on until the page's storage is cleared, and on desktop and iOS beside the save, up to 1,000. Replays, headless runs and the agent tools never write it. A game under `Shell` does not get a launch context. A game with a launch context can save and load game states, and a loaded save goes through `Game::adopt_profile` so the player's records are not rolled back; `LaunchContext::saves` tells a title screen which slots hold a save (see [Saves](saves.md#saves-in-a-game-with-a-launch-context)). A replay of a launched session is version 2 and carries the context in its `launch` field (a replay with content packs is version 3); replays of other games stay version 1, byte for byte as before.
