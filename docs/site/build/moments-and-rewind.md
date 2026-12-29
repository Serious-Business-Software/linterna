---
title: "Moment links, rewind and branch"
weight: 370
description: "Share an exact tick of a recorded run as a URL (moment links, the format and its limits), and rewind a running game with F6, branch a new future and see the old one as a ghost with Game::ghost."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers two things only a deterministic engine can offer cheaply. A moment link is a URL that opens a recorded run at an exact tick, paused there, and says whether the run really ends where the link claims. Rewind and branch is a development scrub bar: press F6, step back through the last 30 seconds, and play on to start a new future, while the old one keeps playing beside it as a ghost. Both rest on the fact that a run is a pure function of its config, seed and inputs (see [Determinism](../concepts/determinism.md) and [Watching and replaying a run](../concepts/replays.md)). To ask questions of a saved run, or to change one and compare, see [Asking questions of a replay](replay-queries.md) and [Branching a replay](branching-a-replay.md).

## Moment links

A moment is a run (the game's name, config, seed, launch context and the inputs of every tick), a tick to pause at, and the state hash the run ends on. The per-tick hashes and events of a full replay are left out: they can be recomputed, and the final hash alone is enough to check the run. A link keeps the moment in the URL fragment, which a browser never sends to a server:

```text
index.html#moment=1&tick=1800&end=3f0c9a1d5e7b2468&run=<data>
index.html#moment=1&tick=1800&end=3f0c9a1d5e7b2468&file=<name>
```

- `moment=1` is the format version; any other is refused.
- `tick` is a plain decimal number (no sign, no leading zeros), at most the run's last tick.
- `end` is the hash of the state after the run's last input, 16 lowercase hex digits.
- `run` is the run as compact JSON, with equal consecutive inputs folded into `[count, input]` pairs (a held key costs one entry), deflated and written in base64url without padding. `file` instead names a file holding the run, for a run too large to travel in a link.
- Exactly these keys, in this order, each once. Anything else is refused: unknown keys, repeats, empty values and characters outside the base64url alphabet. The page may pass the fragment with or without its leading `#`.

A minute of play in which the input changes every seven ticks on average packs to about 2,500 characters, so most moments travel inline. A game that reads the [motion sensors](motion-and-haptics.md) fits only about eight seconds, because its input changes on almost every tick. A run too large for 8,000 characters is linked by a file name instead (`<game>-<end hash>-<ticks>-<digest>.json`, a name that holds no player, device or date), and the player fetches it from `replays/` next to the page. Somebody has to put that file there: keeping files is the job of a `ReplayStore`, and the browser's own store (`SameOrigin`) can only read them, so in the browser a moment too large for a link is an error the player shows instead of a link.

### In the web player

The engine's web build (the Pong page is the working example) takes a link and plays it:

- Opening a link re-runs the whole run, checks it against the claimed end hash, and starts the player paused at the tick, playing the recording back. It never writes progress, saves or profiles.
- The page's "Copy link to this moment" button copies a link to whatever tick the player shows, in live play or in playback. During playback the link shares the whole run played back at the shown tick. Play and Pause resume and stop the player.
- The verdict is `valid` when the run reaches the claimed end hash and `invalid` when it does not. `valid` means: these inputs, from this config and seed, reach this exact state. That is the base for checked speedrun boards (a board stores the link and re-checks it the same way).

The functions a page calls are the web crate's `start_moment(canvas_id, game, fragment, file_text)`, `moment_file(fragment)` (the path to fetch for a `file` link, empty for one that carries its run), `moment_report(game, fragment, file_text)` (open and verify without playing, answering `{"tick": n, "hash": "...", "verdict": "valid"}`), `set_paused(bool)`, `request_moment_link()` followed on a later frame by `take_moment_link()`, and `status()`, whose answer also holds `paused` and `verdict` (`null`, `"valid"` or `"invalid"`). In Rust the web crate has `web::moment::link_of(&session)` and `web::open_moment(game, fragment, file_text)`.

### In your own code

The same pieces work for any host through `linterna::game::moment`. `run_of` takes a session's whole recorded run and the hash after its last tick, `link` writes the fragment of a moment (inline when it fits, else through a store), and `open` builds the session at the moment's tick and checks the run:

```rust,fragment
use linterna::game::moment::{self, MomentError, MomentLink, MomentSource, SameOrigin, Verdict};
use linterna::prelude::*;

/// The link fragment of the tick `session` is at.
fn share<G: Game>(session: &Session<G>) -> Result<String, MomentError> {
    let (run, end) = moment::run_of(session)?;
    let mut store = SameOrigin { prefix: "replays/".into() };
    moment::link(&run, session.tick_index(), end, &mut store)
}

/// Opens a link that carries its run, paused at its tick, and says whether the run is genuine.
fn open_link<G: Game>(fragment: &str) -> Result<(Session<G>, bool), MomentError> {
    let link = MomentLink::parse(fragment)?;
    let MomentSource::Run(run) = link.source else {
        return Err(MomentError::Reference("this link names a file; fetch it first".into()));
    };
    let opened = moment::open::<G>(&run, link.tick, link.end, true)?;
    Ok((opened.session, opened.verdict == Verdict::Valid))
}
```

`moment::open::<G>(run, tick, end, verify)` builds the session from the run's config, seed and launch context and steps the inputs. With `verify` it runs every input, compares the final hash with `end` and seeks back to `tick`, so the session is paused at the tick with the rest of the run still recorded. Without it, it stops at `tick` and the verdict is `Verdict::Unchecked`. `Verdict::Invalid { actual }` carries the hash the re-run really ended on. A `file` link's text is read with `MomentRun::from_json`, which takes either a run or a whole saved replay.

### Limits

Every limit is checked before the work it guards, so a hostile link or file is refused with an error and never a panic, and every link the engine writes reads back.

| Limit | Value | What it is |
|---|---|---|
| `MAX_LINK_CHARS` | 8,000 | The longest link fragment written or read. |
| `MAX_RUN_BYTES` | 4 MiB | What an inline run may inflate to, enforced while inflating, so a small link cannot expand without bound. |
| `MAX_FILE_BYTES` | 16 MiB | A referenced file, checked before it is parsed. |
| `MAX_RUN_TICKS` | 216,000 | An hour at 60 ticks a second, checked on the run lengths before any input is expanded. |
| `MAX_REFERENCE_CHARS` | 160 | A file name in a `file` link. |
| `MAX_CONFIG_BYTES` | 64 KiB | A run's config and launch context together. |

A file name is 1 to 160 characters of `a-z`, `0-9`, `.`, `_` and `-`, ends in `.json` and does not start with a dot, so it can never name a directory, a scheme or another origin.

### What a link refuses

`MomentError` names the reason: `Version` (not format 1), `Malformed` (a key out of order, a bad tick, bad hex or base64, corrupt deflate), `TooLarge` (a limit above), `PastEnd` (a tick after the run's last), `Reference` (a bad file name), `Unsupported` (a store that cannot keep files), `Session` (a different game, or the session's own error), and two that are about what the run holds:

- `PersonalData`: a run whose launch context holds a saved profile (the player's records) is never linked, inline or by file, because a URL is copied, pasted and logged and a kept file is as shareable as the link that names it. A game that starts from a profile is shareable only while its profile is empty.
- `Content`: a run that used content packs (see [Mods and content packs](mods-and-content-packs.md)) cannot be linked yet.

A session resumed from a save, or edited with `with_state`, has no run that replays from tick 0, so `run_of` refuses it too. The launch date stays in a run, because the game's start depends on it; it is a calendar date, not an identity.

## Rewind and branch

In a debug build or a release build with rewind enabled, press F6 while playing:

- F6 pauses the game and opens a scrub bar over the last 30 seconds of play.
- Left and Right move one tick; with Shift held they move a second. Each move is a `seek`, so a long session whose 64 snapshots have spread apart re-runs more ticks per move.
- F6 or Enter plays on from the cursor. The input from then on replaces the old future: a new branch, exactly as a fresh run with the same inputs would play, hash for hash. Resuming at the end of the window changes nothing.
- A session replaced behind the bar's back (a new session, a loaded save, a config reload) closes it and drops the ghost.

Release builds leave rewind off by default. To enable it:

- Build the CLI with `cargo build -p app --release --features rewind`.
- Add `rewind` to the features on your game's `linterna` dependency for a windowed build. If you turn off default features, enable `window` as well.
- Enable the `web` crate's `rewind` feature for a browser build. A web page can ask `rewind_available()` whether its build has it.

The old future goes on as a ghost, a clone of the session before the branch, stepped with its own recorded inputs beside the new one until the old run ends. A game shows the ghost by saying where it is: return one world position (the player, the ball) from `Game::ghost`, and the runner draws a translucent marker there. The default returns `None`, which draws no ghost.

```rust,fragment
use linterna::prelude::*;

impl Game for CoinRush {
    // ...
    fn ghost(state: &Self::State) -> Option<WorldPos> {
        Some(state.player)
    }
}
```

Rewind never touches a game's inputs or state except through `seek`, and the keys it uses are taken before the game sees them while the bar is open (F6 always), so a game needs no code for it beyond `ghost`. To rewind a saved run without a window, change it and see where the two futures part, use the agent `branch` command or `linterna game-branch` ([Branching a replay](branching-a-replay.md)). To turn the moment you rewound to into a test, press F9 (see [From a bug report to a failing test](bug-report-to-test.md)).
