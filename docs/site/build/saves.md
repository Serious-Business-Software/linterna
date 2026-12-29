---
title: "Saves"
weight: 230
description: "How a game saves its state to named slots and loads it back so it plays on identically: SaveGame, slot names, where files live, state versions and migrations, errors, conflicts and optional cloud sync."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers progress saves: a game keeps its state in a named slot and loads it back into a session that plays on exactly as the original run would have (the same hash after every following tick, given the same inputs), plus where the files live, how old saves survive updates, and optional cloud sync. Saves are separate from replays and from `Shell`'s replay-based `SaveSlot`. A save holds one state, not a history, so it stays small however long the game has been played.

A game opts in with `SaveGame`. Its state must also be `Deserialize`, and must read back exactly as it was written (a `#[serde(skip)]` field the hash covers is refused when saving):

```rust,fragment
use linterna::saves::{Migrating, SaveGame};

#[derive(Clone, Serialize, Deserialize)]
pub struct State { /* ... */ }

impl SaveGame for CoinRush {
    const GAME_VERSION: &'static str = env!("CARGO_PKG_VERSION"); // shown beside a save
    const SLOTS: &'static [&'static str] = &["auto", "slot-1", "slot-2"];

    fn label(state: &State) -> String {
        format!("Round {}", state.round) // shown in a list of saves
    }
}
```

`linterna::play(config).saves().run()` turns saving on in the window, on the desktop and on iOS. In the browser, register the game with `web::GameEntry::with_saves::<MyGame>(name, config)` instead of `GameEntry::new`: the same requests and keys keep the slots in the page's `localStorage`, with the same toasts and refusals (see below). F5 saves to the slot `quick` and F8 loads it. They are off if the game sets `QUICK_SAVE_KEYS` to `false`, if the game binds F5 or F8 itself (then both quick keys are off), while a text field is being edited and while a replay plays. From `tick`, `ctx.save_to(0)` saves to the first of `SLOTS` as the state is after that tick, `ctx.load_from(0)` replaces the game with that save after the tick (an index past `SLOTS` shows "Not saved" with "The game has no save slot"), and `ctx.delete_save(0)` empties that slot after the tick (silently, unless it fails; an empty slot stays empty). Like achievements these are output, never state: headless runs, replays and the agent tools ignore them. A toast says "Saved" or "Loaded" with the slot and its label, or "Not saved" or "Not loaded" with why ("No save in quick", "Made by a newer version of the game"). Saves are written off the frame thread, so a save never stalls a frame.

For a CLI game, call `catalog.game_with_saves::<MyGame>(config_json, description)` on an `app::Catalog`. Run `linterna play dig` to try it with the built-in Dig sample. Save requests and quick keys work in ordinary live play. The CLI uses the game's device data folder and reports an error if the platform provides no data path. The `--shell`, `--replay`, and `--record` modes use the replay system.

## Saves in the browser

A game registered with `web::GameEntry::with_saves::<MyGame>(name, config)` saves in the page's `localStorage`, one entry per slot named `linterna.save.<game>.<slot>` (`web::saves::WebSaves`). F5 and F8, `ctx.save_to`, `ctx.load_from` and `ctx.delete_save` work as in the window, with the same toasts and the same refusals, and a save is written at once (the browser has no writer thread). Browsers allow about 5 MiB a site, and Safari clears the storage after seven days without a visit, so treat browser saves as a convenience. Cloud sync is not part of the web player.

## Saves in a game with a launch context

A game that sets `LAUNCH_CONTEXT` (see [Daily runs and profiles](daily-runs-and-profiles.md)) saves and loads like any other. The save keeps the session's launch context (its date, capabilities and entry point, but not the profile or the list of saves), and the window and the web player load it. The save's state holds the game's own copy of its profile as it was when saved, while the player's records since then are in the host's profile, so the game says what a load does with it in `Game::adopt_profile`:

```rust,fragment
use linterna::game::launch::HostProfile;

fn adopt_profile(state: &mut State, host: HostProfile<'_>) -> Result<(), String> {
    match host {
        HostProfile::Latest(profile) => state.records = Records::from_profile(profile),
        HostProfile::Empty => state.records = Records::default(),
        HostProfile::Unknown => {} // the host could not read its profile; keep the save's, nothing is written
    }
    Ok(())
}
```

By default every load is refused (the toast gives the reason), since the engine cannot tell whether a state holds a profile copy. A launch game with no profile copy returns `Ok(())`. A save made before saves kept the context (format version 1) is refused in a launch game with a reason, and still loads in any other game. A save from an earlier day plays on while its run lasts and restarts into today at the first restartable moment, like a session left open overnight. Quick-save keys are on by default, so a daily-run game that must not be replayed from a save sets `QUICK_SAVE_KEYS` to `false` and keeps its `SLOTS` away from the daily.

### Suspend and continue

A title screen can offer "Continue" only when there is a run to continue. `LaunchContext::saves` lists the game's filled slots as the session started, by index in `SLOTS`, with `slot`, `tick`, `saved_at_ms` and `label` (`launch.saved(i)` finds one). Saves that loading would refuse (damaged, another game's, a newer state version) are not listed. The window and the web player fill it for a game with saves; everywhere else, and in a session loaded from a save, it is empty. Like the rest of the context it is in the replay, so a replay starts with the same title screen. The list never changes during a session, so the game keeps its own note of what it saved and deleted:

```rust,fragment
const RUN: u32 = 0; // SLOTS = &["run"]

fn init_launched(config: &Config, seed: u32, launch: &LaunchContext) -> Result<State, ConfigError> {
    let profile = /* launch.profile_as(), as in the daily runs page */;
    Ok(State::new(config, seed, profile, launch.saved(RUN).is_some()))
}

fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
    if state.picked_continue {
        ctx.load_from(RUN);
    } else if state.picked_save_and_quit {
        ctx.save_to(RUN); // saves the state as it is after this tick
        state.screen = Screen::Title;
        state.can_continue = true;
    } else if state.run_just_ended {
        ctx.delete_save(RUN); // a finished run is never continued
        state.can_continue = false;
    }
}
```

Loading a suspended run never rolls back what the player bought or unlocked since: keep that in the profile, call `ctx.save_profile()` when it changes, and take the host's copy in `adopt_profile`, which runs on every loaded save before its first tick.

## Where saves live

The window keeps a game's files in its data folder, which is `linterna::data_dir(name)` where `name` is the game's `Game::NAME`. It is the platform's per-user folder plus the name:

| Platform | Data folder |
|---|---|
| macOS | `~/Library/Application Support/<name>` |
| iPhone and iPad | the same path under the app's own sandbox home, so it is private to the app |
| Web | no folder: the browser's `localStorage` (see below) |

`linterna::data_dir` also computes a folder for Linux (`$XDG_DATA_HOME` or `~/.local/share`) and Windows (`%APPDATA%`), but these pages do not cover those platforms. `data_dir` is `None` when the folder cannot be worked out (for example no home folder is set), and then nothing is saved.

Inside the data folder:

| File | What it is |
|---|---|
| `saves/slots/<slot>.json` | one save per slot, written by `SaveGame` |
| `saves/linterna-progress.json` | [achievements and high scores](achievements.md) |
| `saves/linterna-profile-<name>.json` | the game's [profile](daily-runs-and-profiles.md) (the name with any character other than a letter, digit, `_` or `-` replaced by `_`) |
| `saves/slots/linterna-cloud-auth.json`, `saves/slots/linterna-cloud.json` | the cloud sign-in and the sync record, if cloud saves are on (both stay on this device) |
| `saves/slots/linterna-conflict-<slot>-<time>-<hash>.json` | conflict copies, see below |

A save replaces its file all at once (a temporary file beside it, flushed, renamed over the old one, and on Unix systems the folder flushed too), so a crash or a full disk mid-save leaves the previous save. Slot names are 1 to 40 lowercase letters, digits, `_` and `-`; names starting with `linterna-` are the engine's, and the names Windows reserves for devices (`con`, `prn`, `aux`, `nul`, and `com` or `lpt` followed by one digit) are refused.

Shell slots, achievement records, and launch profiles from `linterna play` go in a `saves` folder beside the config file, or in the current folder with the built-in config. Progress save slots from a save-enabled CLI game go in `saves/slots` in its device data folder. In a Rust launcher, `linterna::play(config).progress_saves(...)` moves the achievement and profile folder.

The web player keeps achievements and the profile in `localStorage` under `linterna.progress.<game>` and `linterna.profile.<name>`. The browser decides how long that lives: the engine's code notes that storage is small (about 5 MiB a site) and that some browsers clear it after a week without a visit.

## What survives an update

Saves are plain JSON files in the data folder, keyed by the game's name and not by its version, so installing a new build of the game or of Linterna leaves them where they are. What happens when one is loaded:

- Every save records the version of the state's shape (`state_version`) and of the file format (`format_version`: 2 for a save of a normal session, which added the launch context, 3 for a save made with content packs, and version 1 saves still load). A new build loads any save whose `state_version` is not newer than its own `STATE_VERSION`, running `migrate` for each version in between. A save made by a newer build of the game, or a newer file format, is refused with a clear error and left untouched. A device still on Linterna 0.7 reads format version 2 saves as made by a newer Linterna, and cloud sync of those slots waits until it updates; nothing is lost.
- The save's own `hash` is not compared with the loaded state: a field added with `#[serde(default)]` changes the hash of a state that still loads correctly, and the end-of-file checksum already catches damage.
- The saved config travels with the save, so a new default config does not change a loaded run.
- The save's tick and seed are kept, so the loaded game plays on from there.
- A rename of the game (`Game::NAME`) means the new build looks in another folder and does not see the old saves, and a save of another game name is refused as `WrongGame`.

Deleting the game's data folder deletes its saves, profile and achievements.

Outside the window, `linterna::saves::Saves` keeps one game's slots in any `SaveStore`: `saves.save("slot-1", &session, now_ms)`, `saves.load("slot-1", snapshot_every)` (a `Session` at the saved tick), `saves.info`, `saves.list()` (every slot with its details, or why it cannot be read; a damaged save is listed, never hidden) and `saves.delete`. `linterna::saves::on_device::<G>()` is the window's folder; `MemoryStore` keeps them in memory for tests. A loaded session holds the ticks from its save on, so it cannot seek earlier or record a replay from tick 0 (`try_record` says so, and an F9 bug report of it has the state and the screenshot but no replay).

When the state changes shape, old saves keep loading:

- A new field with `#[serde(default)]` loads from older saves with its default. Nothing else is needed.
- For anything else (a renamed or removed field, a new meaning), raise `STATE_VERSION` and teach `migrate` the step from the previous version. It runs once per version until the save is current, on the saved state and config as JSON:

```rust,fragment
impl SaveGame for CoinRush {
    const STATE_VERSION: u32 = 2; // version 1 called `coins` `count`

    fn migrate(from: u32, save: &mut Migrating) -> Result<(), String> {
        match from {
            1 => {
                let state = save.state.as_object_mut().ok_or("not an object")?;
                let count = state.remove("count").ok_or("no count")?;
                state.insert("coins".into(), count);
                Ok(())
            }
            _ => Err(format!("unknown state version {from}")),
        }
    }
}
```

A save the game cannot read is refused with a clear `SaveError`, never guessed at: `Refused` (the host would not load it here, with the reason), `Content` (it names content packs that are missing, changed or in another order, see [Mods and content packs](mods-and-content-packs.md)), `NewerState` (made by a newer version of the game), `NewerFormat` (a newer Linterna), `Migration` (no step from that version), `WrongGame`, `Corrupt` (the checksum at the end of every save does not match, or the state does not parse) and `NotASave`. `STATE_VERSION` covers the saved config's shape too.

A test that every game with saves should have: save at some tick, load, and check the hashes match the uninterrupted run.

```rust,fragment
#[test]
fn a_loaded_save_plays_on_like_the_original() {
    let mut saves = Saves::<CoinRush, _>::new(MemoryStore::default());
    let mut full = Session::<CoinRush>::new(Config::default(), 7, 60).unwrap();
    for t in 0..300 {
        full.step(&input_at(t));
    }
    saves.save("test", &full, 0).unwrap();
    let mut loaded = saves.load("test", 60).unwrap();
    for t in 300..600 {
        assert_eq!(loaded.step(&input_at(t)), full.step(&input_at(t)));
    }
}
```

The starter game made by `cargo xtask new` saves this way already, and its tests include that check.

A game whose state holds a `skel` skeleton (see [Skeletal animation](skeletal-animation.md)) registers its skeletons in `SaveGame::prepare()`, which runs before any state is written or read.

## Cloud saves

The same slots can follow a player between devices, through any provider. The `cloud` feature of `linterna` (on by default) lets you hand `Play` a backend:

```rust,fragment
use linterna::saves::cloud::FolderBackend;

linterna::play::<CoinRush>(config)
    .saves()
    .cloud(FolderBackend::new("/Volumes/Shared/coin-rush-saves"))
    .run()
```

The engine owns the rules; a backend only stores bytes. `linterna::saves::cloud::CloudBackend` is a small trait (list, download, a conditional upload, and removing old tombstones), so a provider is an adapter: `MemoryBackend` for tests, `FolderBackend` for a folder on this machine or a network share (`FolderBackend::synced` for a folder that Dropbox or Syncthing copies), and adapters as their own crates. `cloud_http::HttpBackend` (the `cloud-http` feature of `linterna`, which is not on by default and exposes the crate as `saves::cloud_http`) works with any server that speaks the [HTTP protocol](../cloud/protocol.md). No other provider adapter ships at this version. `cloud::conformance::check` runs the checks every backend must pass.

With HTTP, a device signs in once and the game keeps the credentials in a reserved slot of its own save store (they never sync): `HttpBackend::register(url, &mut store)` on the first device, `backend.link_code()` to show a short code there, and `HttpBackend::join(url, code, &mut store)` on another device. After that, `HttpBackend::signed_in(&store)` picks the device up again without a request, so a game started offline still plays and syncs later; `backend.sign_out(&mut store)` forgets it and revokes its token. The engine has no sign-in screen of its own, so the game shows the code and asks for it. Each game keeps its own sign-in, so a player links each game separately. The token only travels over HTTPS (or to this machine, for local testing), and it is kept as plain text in the sign-in slot, which is never uploaded; see the client's known gaps in the [protocol page](../cloud/protocol.md#known-gaps-in-the-client).

The window syncs on a thread of its own when the game starts, then after saves at most every 30 seconds (an idle check runs every 5 seconds), and waits twice as long after each run that finds the cloud unavailable, up to 10 minutes; offline play is never held up. The web player does not sync. Sync decides slot by slot by each save's content: a save changed on one device goes to the other; a deleted save travels as a tombstone (a slot simply missing from the cloud is never taken as a delete); a change beats a delete; and when two devices both changed a slot, the later save wins on both and the other is kept as a conflict copy on the device where the two met. A toast says so. Every save that moves is checked first, so a damaged cloud copy never replaces a good save, and a damaged local save is never uploaded. Applying a delete from another device first keeps the local save as a conflict copy. On a backend without conditional writes (such as a synced folder), every save that sync replaces is kept as a copy. At most three conflict copies are kept per slot.

Conflict copies never sync and never show in `list`. `saves.conflicts()` lists them with their slot and details, `saves.restore_conflict(name)` puts one back in its slot (the next sync sends it out), and `saves.delete_conflict(name)` drops it. A game can also sync itself, from any thread, with `cloud::sync(G::NAME, &shared_store, &mut backend, now_ms)`, which returns what moved; `cloud::try_sync` returns `SyncBusy` instead of waiting while another sync runs. Switching to another account (a backend with another `id()`) starts afresh: saves that differ on the two sides are kept as conflict copies.
