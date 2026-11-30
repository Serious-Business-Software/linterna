# Game API v0 (Pong as the acceptance test): design

Date: 2026-11-29. Owner: Aaron. Status: draft for owner approval.

## 1. Intent

The foundation so far is a deterministic horde benchmark: one built-in behavior (enemies chase a player) that is fast and replays exactly. It is not yet an engine, because there is no way to write a different game. The owner asked whether we were too focused on horde numbers and approved moving a general gameplay layer forward, with a small real game as proof.

Game API v0 turns the foundation into "engine plus games". A game is ordinary Rust code that owns its own fixed-point state and implements one trait. Everything the foundation gives the horde (fixed ticks, exact replays, seeking, state hashes, headless capture, the windowed runner, the gate) works for every game with no extra code. Pong is the acceptance test because it is small, but it still needs everything a real game needs: two players' input, collision, rules, scoring, rectangles, numbers on screen and an AI opponent.

## 2. Goals, non-goals, anti-goals

### Goals

1. A `Game` trait that any game implements. The engine runs a game headless or in a window, records and verifies replays, seeks to any tick, hashes state every tick and captures PNGs at any tick, all generically.
2. A playable Pong in a window: two players on one keyboard, or one player against a deterministic bot, first to N points wins, restart with Space.
3. An agent can do all of this without a human: run Pong for N ticks headless and get the hash; capture any tick as a PNG; dump the full game state at any tick as JSON; record and verify a replay.
4. Reusable fixed-point collision helpers (rectangles and circles, with contact normals and depths) in `fixed`, with WGSL-exact semantics like the rest of `fixed`.
5. The renderer draws colored rectangles, circles and digits as well as sprites, all through the existing single instanced draw.

### Non-goals for v0

- Sound. Games emit named events (such as `"paddle_hit"` or `"score"`) into a per-tick event list that is recorded and testable. Playing them comes later.
- Text beyond digits. A 3x5 bitmap font for 0-9 is enough for scores; full text rendering comes later.
- A general ECS. Pong's state is a plain struct. The trait leaves room for an ECS inside a game's state later.
- Gamepads, touch and the MCP server. The MCP and CLI agent surface (Plan 4) comes right after this plan and builds on these commands.
- Converting the horde into a `Game`. That is the next step, the second game (a top-down survivor game that uses the horde as a library).

### Anti-goals

- Floats in any game state, or anything that makes a replay diverge.
- Pong-specific code in the engine crates. The engine must not mention Pong; Pong lives in its own crate and uses only public engine APIs.
- An API that only works for Pong. Every engine API added here must be one the survivor game will also use.

## 3. Constraints

All constraints of the foundation design (`2026-11-29-horde-foundation-design.md`, Section 3) apply: stable Rust 1.95.0, edition 2024, `#![forbid(unsafe_code)]`, approved dependencies only, every step at most 300 lines and passing `cargo xtask gate`, and the writing rules. Games live under `crates/` because the workspace members are `crates/*` and the root manifest is protected.

## 4. Approaches considered

1. **A trait implemented by Rust game crates, compiled into the app. Chosen.** This fits the owner's decision that gameplay is all Rust for speed (no scripting language). It is deterministic by construction, because the engine owns the tick loop and input. It is also simple to test. The cost is that changing a game needs a rebuild, about a second for a small game crate.
2. **A data-driven ECS with systems registered at runtime.** This is more general, and it is the long-term home for rich entities. But it is much more code before the first game exists, and Pong does not need it. It is deferred, and the trait does not preclude it: a game's state can hold an ECS world.
3. **Scripting (Luau, WASM).** The owner rejected this earlier for performance. WASM game modules could return later for hot reload, behind the same trait.

## 5. The design

### 5.1 New and changed crates

- `crates/game` (new): the `Game` trait, `Inputs`, `TickCtx`, `DrawList`, `StateHasher`, and the generic `Session<G>` (tick, snapshots, seek, replay record and verify, state JSON). It depends on `fixed`, `serde`, `serde_json` and `schemars`.
- `crates/fixed` (changed): collision helpers.
- `crates/render` (changed): solid shapes, a palette, digits, and `build_draw_list` turning a `DrawList` into `SpriteInstance`s.
- `crates/app` (changed): `linterna play <game>`, plus headless `linterna game-run`, `linterna game-capture` and `linterna game-state` for any registered game.
- `crates/pong` (new): the game.
- `xtask` (changed): the no-float rule changes from "banned in `fixed` and `sim`" to "banned everywhere except `render` and `app`", so every game crate gets it automatically.

### 5.2 The trait

```rust
pub trait Game: Sized {
    type Config: DeserializeOwned + JsonSchema;
    type State: Clone + Serialize;
    const NAME: &'static str;
    fn init(config: &Self::Config, seed: u32) -> Result<Self::State, ConfigError>;
    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx);
    fn hash(state: &Self::State, h: &mut StateHasher);
    fn draw(state: &Self::State, out: &mut DrawList);
}
```

- `Inputs` holds up to 4 players. Each is a `PlayerInput { axis: [i8; 2], buttons: u16 }` with named button bits (`ACTION`, `START`, ...). The input for every tick is what replays record.
- `TickCtx` gives the tick index, `rand(stream, id)` built on the existing counter-based `fixed::rand(seed, tick, id, stream)`, and `emit(event: &'static str)` for the per-tick event list.
- `StateHasher` wraps the existing two-lane `StateHash`, with `write_i32`, `write_u32`, `write_fx` and `write_pos`. Each game hashes its own state field by field. There is no derive macro, because proc macros need `syn` and `quote`, which are not approved.
- `draw` is pure, reads state only, and runs at the display rate. Interpolation between ticks is done by the engine: `DrawList` items carry an id, and the engine lerps items with the same id between the previous and current tick's lists.

### 5.3 Session

`Session<G>` owns `config`, `seed`, `state`, the tick index, the snapshot ring and the recorded inputs.
- `step(inputs) -> StateHash`
- `seek(tick)`
- `record() -> GameReplay`, a JSON file of the game name, config, seed, inputs per tick and hashes per tick
- `verify(&GameReplay) -> Option<Divergence>`
- `state_json() -> serde_json::Value`
- `events_this_tick()`

This reuses the ideas, and where possible the code, of `sim::seek` and `replay`. The horde's `Timeline` and `Replay` stay as they are until the horde becomes a `Game`.

### 5.4 Collision helpers in `fixed`

- `Aabb { min: Vec2Fx, max: Vec2Fx }` with `overlaps`.
- `circle_vs_aabb(c, r, b) -> Option<Contact { normal: Vec2Fx, depth: Fx }>`.
- `circle_vs_circle`.
- `reflect(v, normal)`.

These are pure integer math with property tests: contacts are symmetric where they should be, the normal is unit length within 1 raw unit, and the depth is never negative. They are in local units within one chunk, which is enough for Pong and for nearby-object tests in larger games. Cross-chunk queries come later.

### 5.5 Rendering shapes and digits

- The sprite atlas gains layers for a solid square and a solid circle, plus the 10 digits from a 3x5 bitmap font scaled to 32x32.
- `SpriteInstance` stays 16 bytes. `tint` becomes a palette index into a 16-color palette uniform (0 = no tint), and `extra` becomes the per-axis half size in 1/16 units (two u16), so rectangles of any aspect fit in the same instanced draw. When `extra` is 0, the existing uniform `scale_q4` is used.
- `DrawList` items are `Rect { id, center, half, color }`, `Circle { id, center, radius, color }`, `Sprite { id, pos, kind, frame, scale }` and `Number { id, pos, value, digit_height, color }`.

### 5.6 Pong

- **Arena:** 32x18 units inside one chunk, with walls top and bottom and goals left and right.
- **Paddles:** 0.5x3 units, moving at a configured speed from each player's axis.
- **Ball:** radius 0.3 units. It reflects off walls. Off a paddle, its vertical speed depends on where it hit the paddle, and its speed rises by a configured step up to a maximum. It moves in substeps sized so it cannot tunnel through a paddle at maximum speed.
- **Scoring:** a goal scores, emits `"score"`, re-serves toward the player who conceded after a short delay, and the serve angle comes from `ctx.rand`. First to `win_score` (config, default 7) wins. Then the game waits for `START`.
- **Bot:** a deterministic bot (config `p2: "human" | "bot"`) tracks the ball's y with a reaction delay and a speed cap, using only game state. Two bots playing each other give a fully scripted, reproducible match for tests and benchmarks.
- **Config:** a JSON file validated against the `Config` schema. Example: `crates/pong/pong.json`.

### 5.7 App commands

- `linterna play pong [--config <file>] [--set <json-pointer>=<json>]...` opens the window (for example `--set /p2="bot"` for a computer opponent). W/S control the left paddle, Up/Down the right, Space is START and Escape quits. The title shows the score and frame times.
- `linterna game-run pong --ticks N [--set /p1="bot" --set /p2="bot"] [--record <replay.json>]` prints JSON `{ game, tick, hash }`.
- `linterna game-capture pong --tick N --out x.png [--size WxH]` renders a tick headlessly.
- `linterna game-state pong --tick N` prints the state as JSON.
- `linterna game-verify <replay.json>` re-runs a replay and reports the first diverging tick.

These are the commands that Plan 4 exposes over MCP unchanged.

## 6. Acceptance (what "done" means)

1. Pong tests pass:
   - the ball bounces off top and bottom walls;
   - a paddle hit reflects it with an angle set by the hit offset;
   - no tunnelling at maximum speed (a property test over angles and speeds);
   - a goal scores and re-serves;
   - the game ends at `win_score` and restarts on START;
   - bot versus bot for 10,000 ticks is deterministic (same hash on two runs and across `Session::seek`);
   - a recorded replay verifies.
2. A headless capture at a fixed tick of a bot-versus-bot match shows both paddles, the ball and both scores. This is pinned by pixel tests: colors at known positions.
3. `linterna play pong` opens a window that a human can play. The owner plays it.
4. The engine crates contain no mention of Pong. The gate passes on every step.

## 7. Left to the builder

The exact palette colors, the paddle and ball speeds, the bot's reaction delay, the digit glyph shapes, the snapshot interval, and the file split inside each crate, all within the 300-line steps.

## 8. Decisions from the builder check (my calls)

1. **Order:** this plan starts after Plan 3 lands (R5 adds `crates/app` with the windowed runner, and R6 adds headless capture), from the `horde-foundation` tip at that point.
2. **The game registry and options.** The "engine crates", which must never mention a game, are `fixed`, `sim`, `replay`, `render` and `game`. `app` is the launcher: it holds a static registry (`"pong" => run::<pong::Pong>`) and is the only place game names appear. Game-specific options never become app flags. Every game command takes a generic `--set <json-pointer>=<json value>` override applied to the config before validation, for example `--set /p1="bot" --set /p2="bot"`. Pong's config has `p1` and `p2`, each `"human"` or `"bot"`. `game-verify` looks up the game from the replay's `game` field in the same registry.
3. **The view.** The trait gains `fn view(state: &Self::State) -> View`, where `View { center: WorldPos, half_height: Fx }`. The engine fits it to the target's aspect ratio by width or height so the view is always fully visible. Pong's view is the arena centre with half height 9, so a 16:9 target (640x360 in pixel tests) shows exactly the 32x18 arena.
4. **Positions.** Game state and `DrawList` use `WorldPos` (chunk plus local), so drawing is chunk-aware from the start, as the survivor game needs. The collision helpers work on `Vec2Fx` offsets: callers pass positions relative to a nearby origin (`origin.delta_to(p)`), so they work anywhere in the world. Pong puts its arena in chunk [0,0] centred at local (512, 512).
5. **WGSL twins.** The collision helpers are CPU gameplay code and do not run on the GPU in v0, so no WGSL twin is required yet. Their doc comments say a twin and a parity test become required when a GPU kernel uses them. They still follow the `fixed` arithmetic rules (wrapping ops, no floats).
6. **Interpolation.** `DrawList` items carry `snap: bool`. When it is set (for example, when the ball re-serves), the engine draws the current position without lerping.
7. **Replays.** Replays record and verify the per-tick event list as well as hashes.
8. **Tick rate.** The trait has `const TICK_RATE: u32`. The runner's `TickClock` uses it, and config speeds are in units per second.
