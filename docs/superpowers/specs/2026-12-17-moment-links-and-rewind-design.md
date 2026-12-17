# Moment links and in-window rewind (design)

Two features that only a deterministic engine can offer cheaply: a URL that opens a recorded run at an exact tick, and a development scrub bar that rewinds the running game and branches a new future. Lane `moment-links`, steps `ML-*`.

## 1. Moment links

### What a link holds

A moment is a run (game name, config, seed, launch context, the inputs of every tick), a tick to pause at, and the claimed state hash at the end of the run. The per-tick hashes and events of a full `GameReplay` are left out: they are 16 incompressible hex digits per tick, they can be recomputed, and the final hash alone is enough to check the run.

`game::moment::MomentRun` is that run; `MomentRun::from_replay` makes one from any `GameReplay`, and `MomentRun::from_json` reads a run or a full replay file (skipping its hashes and events unread).

### Link format

A moment lives in the URL fragment, which browsers never send to a server:

```
#moment=1&tick=<u32>&end=<16 lowercase hex>&run=<base64url>
#moment=1&tick=<u32>&end=<16 lowercase hex>&file=<reference>
```

- `moment=1` is the format version; any other version is refused.
- `tick` is decimal, no sign and no leading zeros (except `0`).
- `end` is the claimed hash of the state after the last input.
- `run` is the run as compact JSON (`{"game","config","seed","launch","inputs"}`, the inputs as `[count, input]` runs of equal ticks, so a held key costs one entry), deflated (raw DEFLATE, `miniz_oxide`, already approved) and written in base64url without padding.
- `file` is a reference resolved by a `ReplayStore` (below) to a file holding the run's JSON (a `MomentRun` or a full `GameReplay`, both accepted).
- Exactly these keys, in this order, each once. Unknown keys, repeats, empty values and anything outside the base64url alphabet are refused. The page may pass the fragment with or without its leading `#`.

`moment::link(run, tick, end, store)` builds the inline form when the whole fragment fits in `MAX_LINK_CHARS`, and otherwise asks the store to keep the run and returns the `file` form. A store that cannot keep files (`SameOrigin`, the browser's) makes an oversized moment an error, `TooLarge`, which the player shows instead of a link.

### Size limits

| Limit | Value | Why |
|---|---|---|
| `MAX_LINK_CHARS` | 8000 | Links survive chat apps, mail clients and share sheets; browsers take far more, but 8 KB is the common floor. |
| `MAX_RUN_BYTES` | 4 MiB | The inflated JSON of an inline run, enforced while inflating, so a small hostile link cannot expand without bound. |
| `MAX_FILE_BYTES` | 16 MiB | A referenced file, checked before parsing. |
| `MAX_REFERENCE_CHARS` | 160 | A referenced file's name. |
| `MAX_RUN_TICKS` | 216000 | An hour at 60 ticks a second; checked on the run lengths while they are read, before any input is expanded, so a tiny link cannot ask for gigabytes. |
| `MAX_CONFIG_BYTES` | 64 KiB | The JSON of a run's config and launch context together, held raw and checked before either is parsed. |

The writing side checks the same limits: an inline link is only written when its run inflates within `MAX_RUN_BYTES`, a kept file only within `MAX_FILE_BYTES`, so every link written reads back.

A minute of input that changes every seven ticks on average packs to about 2500 characters (`moment_link.rs`), so typical moments travel inline.

### Personal data

A URL is copied, pasted and logged, so it never carries personal data:

- A run whose launch context holds a profile (the player's saved records) is never linked: `link` refuses it with `PersonalData`, inline or by reference, because a kept file is as shareable as the link that names it. Dropping the profile would change the run (the game starts from it), so a launch game's run is shareable only while its profile is empty. A scrubbed or consented form is a later decision.
- A reference is content-addressed: `<game>-<end hash>-<ticks>-<digest>.json`, the digest a 64-bit FNV-1a of the run JSON (so two runs of one length that end in the same state never share a name); it names no player, device or date.
- The launch date stays in a run (the game's start depends on it); it is a calendar date, not an identity.

### Replay stores

```rust
pub trait ReplayStore {
    /// The URL or path the player fetches `reference` from.
    fn locate(&self, reference: &str) -> Result<String, MomentError>;
    /// Keeps `run_json` under `reference`; `Unsupported` for a read-only store.
    fn keep(&mut self, reference: &str, run_json: &str) -> Result<(), MomentError>;
}
```

`SameOrigin { prefix }` resolves `reference` to `prefix + reference` (for example `replays/pong-<hash>-<ticks>.json` next to the page) and cannot keep files. Hosting is out of scope; a Cloudflare adapter (R2 behind a Worker) implements the same trait later. References are checked before any store sees them: 1 to 160 characters of `[a-z0-9._-]`, ending in `.json`, not starting with `.`, so no reference can name a directory, a scheme or another origin.

### Opening a moment

`moment::open::<G>(run, tick, verify)` builds the session from the run's config, seed and launch context and steps the inputs. Without `verify` it stops at `tick`. With `verify` it runs every input, compares the final hash with `end`, and seeks back to `tick` (sessions keep snapshots, so the seek re-runs at most one snapshot interval). The result is the session paused at `tick` and a `Verdict`: `Valid`, `Invalid { actual }` (the run does not reach the claimed hash) or `Unchecked`. A tick past the end of the run is refused; a wrong game, version or config is the session's own error.

`Valid` means: these inputs, from this config and seed, reach this exact state hash. That is the base for verified speedrun leaderboards later: a leaderboard stores the link and re-checks it the same way.

### The web player

- `web::open_moment(game, fragment, file_text)` is the whole decision path, testable on the host: it parses, decodes (or parses the fetched file), opens with verification, and returns the tick, the hash and the verdict. The browser player starts from the very session it opened.
- `web::moment_file(fragment)` returns the URL to fetch for a `file` link (through `SameOrigin { prefix: "replays/" }`), so the page fetches it and passes the text.
- `web::start_moment(canvas, game, fragment, file_text)` starts the player paused at the tick, playing the recording back (never writing progress, saves or profiles). `web::set_paused(bool)` pauses and resumes.
- `web::request_moment_link()` asks the player for a link to the tick it is showing, which `web::take_moment_link()` returns on a later frame, for live play and playback alike; the page's "Copy link to this moment" button writes it to the clipboard. During playback the link shares the whole run played back at the shown tick, and for a `file` moment it names the same file.
- `status()` gains `paused` and `verdict` (`null`, `"valid"`, `"invalid"`).

## 2. Rewind and branch (development builds)

### Availability

`runtime::rewind::AVAILABLE` is `cfg!(any(debug_assertions, feature = "rewind"))`. Desktop debug builds have it; the browser build is always `--release`, so the `web` crate's `rewind` feature turns it on for a development page. Without it the runners create no rewind controller, so release play is byte-for-byte the same code path as before: the key does nothing and nothing is recorded.

### What it does

The session already records every input and keeps up to 64 snapshots, and `Session::seek` puts it at any recorded tick; stepping after a seek replaces the recorded future. Rewind is a controller over that:

- **F6** pauses and opens the scrub bar over the last `WINDOW_SECONDS` (30) seconds of play.
- **Left / Right** move one tick, with **Shift** one second. Each move is a `seek`. (Jumps to the window's ends and seeking by a click on the bar are left for later.)
- A session replaced or stepped outside the bar (a new session, a loaded save, a config reload, a background tick) closes it and drops the ghost.
- **F6** again (or Enter) resumes. Live input then steps from the cursor, which replaces the old future: a new branch. Resuming at the window's end changes nothing.
- The old future is kept as a ghost: a clone of the session before the first step of the branch, stepped with its own recorded inputs alongside the new branch until the old run ends. If the game implements `Game::ghost` (default `None`: one world position, typically the player), the runner draws a translucent marker there.

### Determinism

- Rewind never touches the game's inputs or state except through `seek`, which the agent API already uses headlessly (F-86, F-87 `seek`/`fork`), and the keys it uses are consumed before the game sees them while the bar is open (F6 always).
- A branch is exactly a fresh run with the same inputs: the session after rewinding to tick T and stepping inputs B equals a session stepped with the first T inputs of the old run and then B, hash for hash, and records the same replay. The ghost is a separate session; it never feeds the live one.
- Released games are unchanged (see Availability).

## Tests (done criteria)

- Link round trips: inline and file forms, every field, random runs (proptest).
- Hostile links refused with an error and never a panic: wrong version, bad keys, order, repeats, bad hex, bad base64, truncated or corrupt DEFLATE, a deflate bomb past `MAX_RUN_BYTES`, oversized links, bad references (`..`, `/`, schemes, uppercase), ticks past the end, random strings.
- Web: `open_moment` lands on the exact tick with the state hash of a session stepped directly, verdicts `valid` and `invalid`.
- Rewind: rewinding then playing equals a fresh run with the same inputs (hash at every tick and the recorded replay).
