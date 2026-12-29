# Linterna on-demand tools contract (OT)

## Purpose and scope

There is no editor. A developer asks for one task ("let me tune the jump", "move the start point") and an agent writes a small tool: a data file naming the values to edit and the controls to edit them with. The running game's window opens it as a panel within a second, with no build. The developer drags, sees the game change, undoes, and presses Apply, which writes the values back to the game's config file. The tool stays in the project, so the next time it opens with one key or one short agent call.

Version 1 edits one document: the JSON config file the window was started with. It has panel blocks (slider, number, toggle, choice), undo, redo, revert and apply, shared preferences, and the agent command.

Later, each as its own addition to this contract: colour and curve blocks; world blocks (drag handle, box, path, tile paint, pick); documents other than the config (prefabs, maps, generated content with an authored layer over it); replays that carry a live config change; the web player and phones. Rule 25 fixes what those must keep.

Never: logic in a tool file. No expressions, conditions or links between blocks. A tool that needs a formula needs a better config value.

## Current path (checked 2026-12-24 on `develop` a4054034)

- `Game::Config` is read only at `init`. `Game::State` is `Clone + Serialize`, not `Deserialize`, so the engine cannot patch a state from outside ([game](../../../crates/game/src/lib.rs)). `Session::resume_in` continues from a given state, tick and config, as a loaded save does: it records no replay and cannot seek before its first tick ([session](../../../crates/game/src/session.rs)). `Session::with_state` is not used here: it keeps the old config, which saves and replays then carry, and it adds a snapshot each time.
- `Play::config_file` keeps the config in a file. `ConfigWatch` polls its modification time every 30 frames and `LiveSession::replace_config` restarts the game at tick 0. Playback refuses. For a launch game `LiveSession::launch` takes a new seed and context from its driver, and it starts sessions without content packs ([config](../../../crates/runtime/src/config.rs), [live](../../../crates/runtime/src/launch/live.rs)).
- Config numbers have two common forms: decimal text (Pong's `"16"`) and raw Q16.16 integers (the platformer's `27525`). Neither carries its form in the schema.
- `ui::Host` lays out, resolves and draws a `UiTree`. It writes what the player did into the `Inputs` it is handed, which for the game's own host are recorded. A slider's range is `Fx`, so whole values stop at 32,767. `Host::draw` always uses ids from `ui::draw::UI_IDS` and layers 100 to 127.
- `rewind::AVAILABLE` limits F6 to debug builds or the `rewind` feature. F3, F4, F5, F6, F8, F9 and Backquote are taken; the engine gives F7 no meaning.
- The agent (`linterna mcp`, `repl`) and a game window are separate processes with no link between them. The agent reads and writes only inside its `FileRoot`; its `write_new` replaces a file atomically, with a full disk sync. `.linterna/` holds scratch output and is ignored by git in this repository.
- The protocol has 20 commands and 17 responses, pinned by `crates/agent/tests/ui_command_count.rs`; `crates/app/tests/mcp_ui_tool.rs` pins 20 MCP tools.
- No `preserve_order` in `serde_json`, so writing a parsed config back would reorder its keys.

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `tools` (new) | The tool file, preferences, number forms, the edit history, splicing values into JSON text, its own atomic file write, the mailbox files (rules 1 to 13, 18 to 21). No window, no game type; callers pass the time in | `fixed`, `serde`, `serde_json`, `schemars` |
| `game` | `Game::retune` (rule 14) and `Game::TOOLS_KEY` (rule 23), both forwarded by `Shell<G>` | none |
| `runtime` | The panel, its input and its place in the frame loop, applying a config to the live session (rules 14 to 17, 22 to 24) | `tools`, desktop only |
| `agent`, `app` | The `tool` command and MCP tool (rules 18 to 21) | `tools` |
| `linterna` | `Play::tools(dir)` | none |

## The seam

A tool is `<dir>/tools/<name>.tool.json`, where `dir` is the folder given to `Play::tools`:

```json
{"title": "Jump", "game": "platformer", "blocks": [
  {"slider": "/jump_speed", "label": "Jump speed", "as": "fx_raw", "min": "0.1", "max": "1", "step": "0.01"},
  {"slider": "/gravity", "label": "Gravity", "as": "fx_raw", "min": "0.005", "max": "0.05", "step": "0.001"}]}
```

```rust
// tools
struct Tool { title: String, game: String, blocks: Vec<Block> }       // unknown fields refused
enum Block {                                                          // the key names the kind and holds the pointer
    Slider { slider: String, label: Option<String>, r#as: Form, min: Dec, max: Dec, step: Dec, unit: Option<String>, scale: Option<u32> },
    Number { number: String, /* as Slider, min, max and step optional */ },
    Toggle { toggle: String, label: Option<String> },
    Choice { choice: String, label: Option<String>, options: Vec<Value> },
}
enum Form { Int, FxRaw, FxText, Float }                               // int, fx_raw, fx_text, float
struct Dec(String);                                                   // exact decimal text, never f64
struct Edit { path: String, old: Value, new: Value }

// game::Game
fn retune(_state: &mut Self::State, _config: &Self::Config) -> bool { false }
const TOOLS_KEY: bool = true;

// runtime: everything the panel does, with no window, as `Rewind` and `route_dev_key` are
struct ToolPanel<G: Game> { .. }      // takes host events, the LiveSession and the time; gives back the events the game may see
```

The agent command and its answers:

```json
{"command": "tool", "action": "open", "name": "jump", "tool": {"title": "Jump", "game": "platformer", "blocks": []}}
{"response": "tool", "name": "jump", "status": "requested", "window": "platformer-9f3a61c2"}
{"command": "tool", "action": "result", "name": "jump"}
{"response": "tool", "name": "jump", "status": "done", "edits": [{"path": "/jump_speed", "old": 27525, "new": 31457}]}
```

## Rules

### The tool file

1. **Shape.** 1 to 32 blocks and at most 16 KiB. `name` is 1 to 48 characters of `a-z`, `0-9` and `-`, starting with a letter. `title`, `label` and `unit` are plain text of at most 64 characters. A tool is refused whole, naming the block index and field at fault, and never opens partly.
2. **Pointers.** Every block names one RFC 6901 pointer that resolves in the running config, completed with the game's defaults (rule 11). Two blocks may not name the same pointer, or one an ancestor of the other. The value there must fit the block: a boolean for `toggle`, a value `as` can read for `slider` and `number`, a value equal to one of 2 to 32 distinct `options` for `choice`.
3. **Number forms.** `int` is a JSON integer; `fx_raw` a JSON integer holding raw Q16.16; `fx_text` a JSON string `Fx::parse` accepts; `float` any JSON number. The author states the form, because the config does not say. `min`, `max` and `step` are exact decimals in shown units, `min < max`, `step > 0`, and a slider has at most 10,000 steps.
4. **Shown units.** The shown value is the stored value times `scale` (1 to 1,000,000, default 1), so a per-tick speed shows per second with `scale` 60. Shown to stored is exact decimal arithmetic rounded once, half away from zero, to the stored form's resolution: 1 for `int`, 1/65536 for `fx_raw` and `fx_text`, nine decimals for `float`. `fx_text` alone rounds toward zero, as `Fx::parse` does, so that a picked 0.3 is written "0.3" and not "0.30001". `fx_text` and `float` are written as the shortest decimal that reads back as that stored value. A `min` or `max` outside the form's range is refused, as is a slider where two neighbouring steps store the same value.
5. **Slider positions.** The slider's position is the step number, not the value, so `UiTree`'s `Fx` range always holds it. A stored value is on step `k` when step `k` stores that value, and then shows step `k`'s own decimal text, so `0.48` never shows as `0.47999572`. Any other stored value, between steps or outside `min..=max`, shows to six decimals and is not changed until the user moves that slider.

### Edits

6. **One edit.** A drag, a key repeat run, a typed number, a toggle or a choice is one edit, made when it ends: `path`, and the values before and after. While a drag lasts, its newest value is tried on a game that has `retune`, at most once a frame, until one try takes over 8 ms, after which that tool tries values only when a drag ends; for any other game the value reaches the game only when the drag ends (rule 14). An edit that ends where it began is dropped, and the game goes back to the value it had.
7. **Undo.** Undo and redo step through the edits in order; a new edit drops the redo tail. Revert returns every pointer to its value when the tool opened, as one undoable step. Undo restores the exact earlier JSON value, not a rounded one. The history holds 256 steps, dropping the oldest, and Revert still works after that.
8. **Refused values.** Each change is checked before it reaches the game: the whole config must deserialize to `G::Config` and `Game::init_content` must accept it, with the session's seed, launch context and packs. Where rule 14 opens a session on the config, that opening is the check, so `init` runs once a try. A refused value leaves the game and the history as they were, and the panel shows the game's message under the block.
9. **Apply and leaving.** Apply writes the net change since the last write to the config file. Done applies, then closes. Nothing else writes the config file. Anything the user or agent does that would drop unapplied edits asks first, with Apply, Discard or Cancel: closing the panel, opening or replacing a tool, the window's close button, and Escape where it would quit the window. Discard returns the game to the values last written to the file, or only drops the edits when the session was already replaced by a loaded save. Escape while a number is being typed cancels the typing; in an `EscapeKey::Back` game it otherwise goes to the game. A quit the system forces drops them. When the session is replaced under the panel (a loaded save, an ended session, a new launch), the edits stay unapplied in the panel and the new session starts on the edited config, except a loaded save, which keeps its own config: the panel then closes after offering Apply or Discard.

### Writing the file

10. **Only the edited values change.** The file is read again at Apply, and each edited value's own text is replaced in it. Every other byte stays, comments aside (JSON has none), so a diff shows only the edited lines. The result is parsed and checked as in rule 8 before it is written in one atomic replace.
11. **Missing keys.** The panel works on the config as `G::Config` serializes it, which names every field. A pointer the file lacks is added as the last key of its nearest existing parent object, indented as its siblings are, with whole missing parents taken from the completed config. A missing array item is refused.
12. **Changed on disk.** The panel keeps the file's own value, or its absence, at each pointer as read when the tool opened, after each Apply, when a change on disk is taken in and when a conflict is answered. This, not the completed config, is what a change on disk is measured against, so `16.0` read by the game as `16` is no conflict. While a tool is open the panel handles changes to the file in place of `ConfigWatch`'s restart. A file whose completed config equals the live one, as after Apply, changes nothing. A change only at pointers without unapplied edits is taken in and reaches the game by rule 14. A change at a pointer with an unapplied edit names the pointer and both values, with Keep mine and Take theirs, and Apply writes nothing until it is answered. A file that does not parse, or that the game refuses, is reported and the live config stays. With no tool open, `ConfigWatch` restarts as before, except that a file whose completed config equals the live one no longer does.
13. **`--set`.** `Play` has no overrides, so version 1 has none to consider. If `linterna play`, which takes `--set`, gains tools later, a pointer at, above or below a `--set` must be refused.

### The running game

14. **Taking effect.** A changed config reaches the game one of two ways. `Game::retune(state, config)` returning `true` means the game took the new tuning into its state, and play goes on from this tick. It runs on a copy of the state, and the live session is replaced by `Session::resume_in` with the new config and that state at the same tick, keeping the seed, launch context and packs. This is a change to the running session, not a new one: only the session and `LiveSession`'s config are replaced. The tick clock, render plans, pending session, restart checks, services, video and the game's UI go on as they were, services are not told again, and `take_cycled` stays false; an open rewind bar closes. The default returns `false`, and then, once the edit ends, the engine re-runs the game from tick 0: the same seed, launch context, packs and recorded inputs, on the new config, up to the current tick. The same inputs on new values can leave the player somewhere else, so a game meant to be tuned by feel should implement `retune`; the guide says so.
15. **Re-runs.** A re-run steps a second session, at least one tick and otherwise up to 8 ms of ticks a frame, while the live game is paused and the panel shows progress and Restart instead. It replaces the live session when it reaches the tick it started from. A newer edit abandons it and starts again. If the re-run emits `END_SESSION` it stops at that tick, takes over there, and leaves the new session pending as `LiveSession::seek` does. A session of more than 36,000 ticks, a resumed one, one edited by `with_state` or one with host services restarts at tick 0 instead, and the panel says so. A restart made by a tool keeps the running session's seed, date, entry and packs, but takes the player's latest profile from the launch driver, as does rule 8's check on a resumed session, so a restart never writes an older profile over a newer one. A re-run keeps its recorded context whole, and its events reach neither the driver nor the services. The panel also has Pause.
16. **What is recorded.** The panel's input never reaches `Inputs`. After a re-run or a restart the session is an ordinary recorded run on the new config, so its replay verifies. After `retune` it is a resumed session: saves hold the new config, rewind stops at the last live edit, and there is no replay from tick 0, so F9 saves the state and picture without one and its README says why (today it fails on such a session). The panel shows "live edit" and Restart. `LiveSession`'s config becomes the new one either way. For before and after, the session as it was before the first live edit is kept until the tool closes, and its replay can be saved from the panel, in a folder like a bug report's under `<dir>/bug-reports`; the edits themselves are config values, so `branch` compares the two.
17. **Refused sessions.** A tool does not open during playback, an online match or a game with no `Play::config_file`. The reason is shown and returned.

### The agent

18. **Command.** `tool` has six actions. `open` with `tool` checks its structure (rules 1, 3 and 4), then asks the window to open it; without `tool` it reopens the saved one. With a live window the new file waits beside its request under the request's token, and the window saves the tool, as it read and opened it, only once it has opened, so a refused or cancelled tool never replaces a good one, and neither does a file changed after the window read it. The request says whether a new file waits (`open_new`) or the saved one is meant (`open`). With no live window it is saved directly. Only the window knows the running config, so `requested` does not mean rule 2 holds; `result` then says `open` or `refused`. `list` gives names and titles for a game. `result` gives the status and net edits. `close` asks the window that has the tool open to close it, which follows rule 9; where none has, it asks as `open` does. When the user cancels, or presses F7 or closes the window before answering, an `open` that waited is `refused` with that reason, and after a `close` the tool stays `open` with the reason. `delete` removes a saved tool. `prefs` reads the preferences or merges the fields given. A field the action does not take is refused. An error says what to do next, lists the valid choices where there are any, and has the code `no_window` when there is no window to ask.
19. **Small answers.** No answer holds the config, the state, a picture or the tool's own text. `result` has at most one entry per pointer: its value when the tool opened and its value now. `status` is `requested`, `open`, `done`, `closed` or `refused` with `reason`; `applied` says whether the file has the edits. A typical open request is under 400 bytes and a reopen under 80.
20. **Mailbox.** Window and agent meet in `<dir>/.linterna/live/`. A window with `Play::tools` makes a random token at start, so its name `<game>-<token>` is never reused, writes `<window>.json`, renews it every second and removes it at exit. One not renewed for 5 seconds is dead, and the next writer removes its files. Each request is a file of its own, `<window>.<request token>.request.json`, taken and deleted by the window in order of modification time, then name. The window writes `<window>.<tool name>.result.json` whenever that tool's status or edits change, naming the last request it took, and before it deletes that request; while a request for a tool waits, `result` says `requested`. Mailbox files are written to a temporary file and renamed, without a disk sync, off the frame thread. Requests hold a tool name and an action only, never a path or a value, and the window reads the tool from the saved or waiting file and checks it again. No live window is an error saying how to start one, after the tool is saved. Several are an error listing them, answered with `window`.
21. **Paths.** `dir` must be a folder inside the agent's root, links followed, and defaults to it. Tool names cannot form a path (rule 1). The agent never writes the config file; only the window's Apply does.

### The panel

22. **Its own host.** The panel has its own `ui::Host`, tree and scratch `Inputs`, resolved once a frame. The game and its `ui::Host` do not see a pointer that is over the panel or was pressed on it, its moves and wheel included: they keep the last position outside it. They do not see key presses while a number is being typed, but always see the release of a key or button they saw pressed. Everything else reaches the game as before, except while the game runs no tick, because the panel paused it or its inputs run again: a press made then reaches the game once it runs, if it is still held, and its wheel and text do not. When the console opens, what the pointer or a key held ends there. An open panel releases a locked pointer, as the console does. The panel is drawn into a list of its own, then added after everything else on layer 127 with its clips kept and ids from a range that no game UI, overlay, console or profiler uses. It never appears in captures, screenshots, clips or bug reports.
23. **F7.** F7 opens the tool this window opened last, or the list of the game's tools when there is none yet, and closes the open one. Shift and F7 give the open panel the keyboard, so that arrows, Tab and Enter work its controls, and give it back. F7 acts with the next frame, after what was pressed before it, and a second press before the tool or the list has come takes back the first. The list takes Up, Down, Enter, Escape and the pointer over it. The console, when open, takes F7 first; rewind's arrows and Enter wait while a tool has the keyboard. A game that uses F7 sets `Game::TOOLS_KEY` to `false`, which turns off both.
24. **Builds.** Tools exist in desktop debug builds and desktop release builds with the `tuning-tools` feature, when `Play::tools` is set. Elsewhere `Play::tools` does nothing and no file is read or written. A game that never calls it behaves and draws exactly as before.
24a. **Preferences.** `<dir>/tools/prefs.json` applies to every tool and is watched while a panel is open: `side` (`left`, `right`), `width` (240 to 640), `text_scale` (100, 125, 150, 200), `theme` (a theme file under `dir`), `number_style` (`slider`, `stepper`) and `pause_on_open`. Every field is optional; the defaults are the right side, 360 wide, 100 percent text, the default theme, sliders and no pause. A panel under 280 pixels wide has no room for a slider and shows steppers. An unknown field or bad value is reported by name, and the last good preferences stay.

### Later additions

25. **What they must keep.** Tool files stay data with no logic. A block edits one named value in one document. Every edit is a path, an old and a new value. Only Apply writes. World blocks edit positions stored in a document, in the form rule 3 gives. Edits to generated content go to an authored document the game applies over the generator's output, never into the output.

## Conformance tests

1. **Tool files** (1 to 3): the example parses; each refusal in rules 1 to 3 names its block and field; a parsed tool writes back to an equal one.
2. **Numbers** (3 to 5): for every step of 1,000 seeded sliders in each form, step to stored to step gives the same step and shows its text; stored to text to stored is exact; `scale` 60 on raw Q16.16; the extremes of each form; `0.48` in `fx_raw`; an off-step value untouched until moved.
3. **History** (6, 7): seeded runs of 10,000 edits, undos, redos and reverts match a model that keeps every whole config.
4. **Splicing** (10 to 12): for seeded JSON documents with odd spacing, escapes, repeated key names at different depths and CRLF, a splice equals the parsed document with that value replaced, and all bytes outside the value are the same; missing keys at the top, nested and in an empty object; a file saying `16.0` for a live `16` is no conflict; both conflict answers.
5. **Refused values** (8): in `runtime`, a value a scratch game's `init` refuses leaves the session's hash, tick and config as they were; in the panel, the history and file are unchanged too and the message is in the panel's tree.
6. **Re-run** (14 to 16): in a scratch game without `retune`, after a change at tick 600 the session equals a fresh one on the new config stepped with the same 600 inputs, hash for hash, and its replay verifies; packs, seed and launch context are kept; a newer edit wins; an earlier `END_SESSION` stops it there; a tick slower than 8 ms still makes progress; each case in rule 15 restarts, with the same seed, context and packs.
7. **Retune** (14, 16): a scratch game that returns `true` keeps its position and tick and gets the new value; with a new value every 8 ms frame at 60 ticks a second, ticks run throughout and no service signal repeats; after a profile save and a live edit, a restart starts from the newest profile; F9 writes a report; a save made then and loaded again has the new config and the same hash; rewind stops at the edit; one that changes the state and returns `false` leaves the live state unchanged.
8. **Isolation** (22, 24): through `ToolPanel` with recorded host events, a script that never touches the panel gives the game the same `Inputs` with it open as without; hovering, scrolling, a press that ends off the panel and typing never reach the game; a key held when typing starts is released for the game; draw items keep every game item unchanged and in order, with no shared id. In `linterna`, options without `Play::tools` make no panel. A drag that tries 600 values leaves one edit.
9. **Mailbox** (18 to 21): open, edit, apply and result through two `tools` endpoints in one test, with the time passed in; a dead window; two windows; two agents asking at once; results of two tools; a request that is not JSON; a name with a path in it; a tool file changed after it was requested; a refused replacement leaves the saved file as it was; `result` straight after a reopen is not the last run's; Discard after an Apply keeps the applied values.
10. **Front ends** (18, 19): the `tool` examples in `docs/AGENT-INTERFACE.md` answer the same through the library, the REPL and MCP; the size limits of rule 19 hold on the jump tool.
11. **One loop** (all): through `ToolPanel` on the platformer, open the jump tool by request, drag the slider through host events, undo, drag again, Done: the file differs in one value, `result` is that one edit, the player's position did not jump, and the file watch then restarts nothing. Closing with an unapplied edit asks, for each way of leaving in rule 9 that reaches the panel.

## Steps

| Step | What | Tests | Gate flags |
| --- | --- | --- | --- |
| OT-0 | This contract | none (docs) | `--no-test-reason` |
| OT-1 | `tools`: tool file, checks and number forms. A new crate, so plain `tests/*.rs` files | 1, 2 | `--allow-new-member tools`, `--allow-protected-edits Cargo.lock` |
| OT-2 | `tools`: history and splicing | 3, 4 | |
| OT-3 | `game`: `retune`, `TOOLS_KEY` and their `Shell` forwarding; `runtime`: live edit, re-run and restart on `LiveSession`; `ConfigWatch` ignoring an equal config; F9 on a resumed session | 5 (`runtime` part), 6, 7 | |
| OT-4 | `ToolPanel`: tree, host, input, drawing, preferences | 5 (panel part), 8 (`ToolPanel` part) | as below |
| OT-5 | `tools`: mailbox; `Play::tools`, F7, Apply and rule 9 in the window | 8 (`linterna` part), 9 | |
| OT-6 | The agent command, MCP tool and docs | 10 | `--allow-protected-edits` for `crates/agent/tests/ui_command_count.rs`, `crates/agent/tests/branch_command.rs` and `crates/app/tests/mcp_ui_tool.rs`, counts only |
| OT-7 | The platformer: `retune`, a config file and `Play::tools` in its binary, the jump tool, and a guide page | 11 | |

OT-1 comes first. OT-2 and OT-3 can then run in parallel; OT-4 needs both. A step over the gate's line limit is split. Each step that adds the `tools` dependency also names `Cargo.lock` and the changed manifest in `--allow-protected-edits`. OT-3 touches `game` and `runtime`, which 3D Track 7 also plans to change, so it should land before Track 7's sound steps start or after they finish.
