# Make your first Linterna game

Linterna is a deterministic 2D and 3D engine: the same config, seed and inputs always produce the same game, tick for tick, on every machine. That makes games easy to test, replay and hand to an agent. This guide gets a game on screen and under test.

## Try the samples

From the repository root:

```sh
cargo run -p samples --bin dodge        # top-down: survive the chasers
cargo run -p samples --bin platformer   # run, jump and collect coins
cargo run -p samples --bin tag          # two players on a split screen, with a minimap, a hit flash and a CRT
cargo run -p samples --bin garden       # a garden with a shop that sells through a pretend store
cargo run -p samples --bin samples      # a check of a phone's tilt, shake, fingers and haptics
cargo test -p samples                   # every sample, played headlessly
```

Keys for player one: WASD to move, J or Shift for Action, Space for Start, Backspace for Back, Escape to quit. Player two uses the arrow keys. Gamepads work too. [Keys, buttons and Escape](#keys-buttons-and-escape) lists every default.

`crates/samples/src/dodge.rs` and `crates/samples/src/platformer.rs` are complete games of about 250 to 300 lines each. Copying one is the quickest start.

## Start a game

Make a new game from the starter:

```sh
cargo xtask new coin_rush                       # crates/coin_rush, part of this workspace
cargo xtask new coin_rush --path ~/games/coin_rush   # a crate of its own, outside this repository
```

Both copy `crates/starter`, a small complete game: move with WASD, a stick or the D-pad, collect coins before the clock runs out, press Action to play again. Everything named `starter` is renamed (`coin_rush`, and `CoinRush` for the game type). Then:

```sh
cargo run -p coin_rush      # play it (inside this repository)
cargo test -p coin_rush     # its tests, headless
```

Outside the repository, run `cargo run` and `cargo test` in its folder; it depends on this checkout's `crates/linterna` by path.

The game lives in `src/lib.rs`, so tests can use it, and `src/main.rs` plays it:

```rust
linterna::play::<coin_rush::CoinRush>(coin_rush::Config::default())
    .config_file(concat!(env!("CARGO_MANIFEST_DIR"), "/coin_rush.json"))
    .run()
```

To change the default keys for your game, add to them with `bind` or replace them with `bindings`:

```rust
use linterna::bindings::Action;
linterna::play::<CoinRush>(config)
    .bind(0, Action::MoveLeft, "key:ArrowLeft")   // player one also runs with the arrows
    .bind(0, Action::Action, "key:ArrowUp")
    .run()
```

Sources are written `key:<KeyCode>` (such as `key:KeyA`, `key:ArrowUp`, `key:Space`), `mouse:Left` or `pad:South`. `linterna::bindings::ActionMap::default()` holds the engine's defaults.

`linterna::play(config).action_map()` returns the bindings `run` will use, so a test can check them.

`config_file` keeps the config in `coin_rush.json` (written from `Config::default()` if missing). Edit and save it while the window is open and the game restarts on the new numbers; a file that does not load is reported in the terminal and play goes on. A file saved with the values the game already runs on restarts nothing.

### Tuning a running game

A game's config is read when a session starts, so a config changed while the game runs needs a way in. `Game::retune` is that way: put the new tuning into the state and return `true`, and play goes on from the same tick with the new values.

```rust
impl Game for CoinRush {
    // ...
    fn retune(state: &mut State, config: &Config) -> bool {
        state.speed = config.speed;
        state.jump = config.jump;
        true
    }
}
```

Without it (the default returns `false`) the engine plays the recorded inputs again from tick 0 on the new config, up to the tick you were at. The same inputs on new values can leave the player somewhere else: a higher jump lands on another ledge, and everything after it differs. So a game meant to be tuned by feel, one where you drag a value and want to feel the next jump, should implement `retune`.

- Change only what the config tunes, and everything it tunes: speeds, forces, timers. Leave positions, scores and anything else the player did.
- The config has already passed `init`, and `state` is a copy that is used only when you return `true`.
- Return `false` when a change cannot be taken in halfway, such as another level size; the engine then runs the inputs again.
- A session that was retuned holds no replay from tick 0, since its inputs were played on more than one config. Restart it to record one.
- Inputs are not run again, and the game restarts at tick 0 instead, after a loaded save, a retune or a direct state edit, in a game with host services, and past 36,000 ticks (ten minutes at 60 a second).

On-demand tools edit a running game this way: small panels of sliders, numbers, toggles and choices that change the config while you play. A game has them once it says where its config file and its tools are:

```rust
linterna::play::<CoinRush>(Config::default())
    .config_file(concat!(env!("CARGO_MANIFEST_DIR"), "/coin_rush.json"))
    .tools(env!("CARGO_MANIFEST_DIR"))
    .run()
```

An agent writes a tool and opens it in your window (see [tool](AGENT-INTERFACE.md#tool)), and it stays in the project as `tools/<name>.tool.json`. To see one, run `cargo run -p samples --bin platformer`, press F7 and then Enter.

- F7 lists the game's tools, then opens and closes the last one. On a Mac whose top row is media keys, press fn and F7. A game that uses F7 itself sets `const TOOLS_KEY: bool = false;`.
- Drag a slider and the game changes as you drag. Undo, Redo and Revert step back and forth, and Pause stops the game.
- Apply writes your changes to the config file, and Done writes them and closes the tool. Only the values you changed are touched. Closing with changes you have not applied asks first: Apply, Discard or Cancel.
- Shift and F7 give the panel the keyboard, and again (or Escape) gives it back.
- Tools exist on a desktop, in debug builds and in release builds with the `tuning-tools` feature. Elsewhere `tools` does nothing. `config_file` does work in a release build, so a game that should ship with its built-in values sets it only when `cfg!(debug_assertions)` is true, as the platformer sample does.
- Commit `tools/*.tool.json`, and ignore `.linterna/` and `tools/prefs.json`, which is how you like the panel.

## Keys, buttons and Escape

A game never sees keys. Each tick it gets `inputs.players[p]` for four players: `axis` (`[x, y]`, each `-1..=1`, x right and y up) and `buttons`, a bitset of the `buttons::` constants. The window turns keys, mouse buttons and gamepads into those through the bindings: each `linterna::bindings::Action` is one axis direction or one button.

| `Action` | What the game sees | Player one | Player two | Gamepad (every player) |
|---|---|---|---|---|
| `MoveLeft`, `MoveRight` | `axis[0]` -1, 1 | A, D | Left, Right arrows | D-pad, left stick |
| `MoveDown`, `MoveUp` | `axis[1]` -1, 1 | S, W | Down, Up arrows | D-pad, left stick |
| `Action` | `buttons::ACTION` | J, Shift, left mouse button | `/` | South (A on Xbox) |
| `Start` | `buttons::START` | Space | Enter, keypad Enter | Start |
| `Back` | `buttons::BACK` | Backspace | none | Select |
| `Secondary` | `buttons::SECONDARY` | right mouse button | none | West (X on Xbox) |
| `Run` | `buttons::RUN` | Left Shift | none | Left trigger |
| `Interact` | `buttons::INTERACT` | E | none | East (B on Xbox) |
| `Sleep` | `buttons::SLEEP` | Z | none | North (Y on Xbox) |

Players three and four have the gamepad column only. The stick deadzone is 0.25. Left Shift is both Action and Run for player one, so a game that uses both should rebind one. In a `bind` or `bindings` source, keys use winit's `KeyCode` names: `KeyA` to `KeyZ`, `Digit0` to `Digit9`, `ArrowUp`, `Space`, `Enter`, `Escape`, `Backspace`, `Tab`, `ShiftLeft`, `ControlLeft`, `AltLeft` (and their `Right` forms), `Slash`, `Period`, `Comma`, `Semicolon`, `Quote`, `BracketLeft`, `BracketRight`, `Minus`, `Equal`, `Backquote`, `Backslash`, `Numpad0` to `Numpad9`, `NumpadEnter` and `F1` to `F12`. Mouse buttons are `mouse:Left`, `mouse:Right` and `mouse:Middle`; gamepad buttons are `pad:South`, `East`, `West`, `North`, `DPadUp`, `DPadDown`, `DPadLeft`, `DPadRight`, `LeftBumper`, `RightBumper`, `LeftTrigger`, `RightTrigger`, `Start`, `Select`, `LeftThumb` and `RightThumb`.

These keys belong to the window: F3 shows and hides the debug overlay (see [The debug overlay](#the-debug-overlay)), F4 switches it to the profiler, Backquote opens the developer console, F5 and F8 quick-save and quick-load in a game with saves, F6 rewinds in a debug build, F7 opens the game's tools where it has them (see [Tuning a running game](#tuning-a-running-game)), F9 saves a bug report (see [Watch a run](#watch-a-run)), and Escape closes the window by default, before the game sees it. A game that pauses or goes back on Escape, as most games do, owns it with one line in its `Game` impl:

```rust
impl Game for CoinRush {
    // ...
    const ESCAPE: EscapeKey = EscapeKey::Back;
}
```

Escape then presses player one's Back button (as Backspace and the gamepad's Select do), so `buttons::BACK` is the game's pause or back key, and the window closes with its close button or the system's quit shortcut (Cmd+Q on macOS). `ButtonEdges` tells a press from a hold, so one press of Escape pauses once. `game::Shell` owns Escape this way. The browser player does the same: Escape is Back in a game that owns it, and does nothing in any other.

## What each part does

- **`init`** builds the starting state from the config. Return `ConfigError::Invalid` with the field name for a bad config; agents and tools show it.
- **`tick`** advances one fixed step. `inputs.players[0]` holds the axis (`-1..=1` on each) and a button bitset; test buttons with `input.buttons & buttons::ACTION != 0`.
- **`hash`** folds the state into a hash. Include everything that affects play. Replays and tests compare these hashes.
  `h.write(&value)` writes any `HashState` value in one call: integers, `bool`, `Fx`, `WorldPos`, `TileCoord`, and `Vec`, `Option`, arrays, tuples and `BTreeMap`s of them. For your own types, `impl HashState for Guard { fn hash(&self, h: &mut StateHasher) { ... } }` rather than an inherent `pub fn hash`, which clippy's `should_implement_trait` flags.
- **`draw`** lists what to show: rects, circles, see-through fills, sprites, text and numbers in world units. The id (the first argument of `push`) should stay the same for the same thing across ticks, so the renderer can smooth motion between ticks.
- **`view`** says where the camera looks and how many world units fit half the screen height.

## The determinism rules

Every rule below keeps a replay identical:

1. **No floats in game state or logic.** Use `Fx`, a fixed-point number (`Fx::ONE` is one unit), with `+ - * /`, and `Vec2Fx` and `WorldPos` for vectors and positions. Build values with `Fx::from_int(3)` or `Fx::parse("1.5")`.
2. **All randomness comes from `ctx.rand(stream, id)`.** It is seeded from the session seed. Give each kind of draw its own `stream` and a changing `id`, such as a spawn counter. Outside a tick, such as building a level in `init`, use `Rng::new(seed)` (or `Rng::with_stream(seed, stream)`) for `below`, `range`, `chance`, `fraction`, `choose` and `shuffle`; it is integer only and replays the same draws for the same seed.
3. **No `HashMap` iteration, clocks or threads in `tick`.** Use `Vec` or `BTreeMap`.

To store `Fx` or `Vec2Fx` in state or config, add `#[serde(with = "linterna::game::serde_fx")]` (or `serde_fx::vec2`). Positions use `linterna::game::serde_pos`. A config field also needs `#[schemars(with = "i32")]`. Values are written as raw integers, so `65536` is one unit.

## Random numbers outside a tick

`ctx.rand(stream, id)` is `linterna::fixed::rand(seed, tick, id, stream)` with the session's seed and the current tick. Where there is no `TickCtx`, such as building a level in `init`, call it yourself with the seed `init` receives. `rand_below(r, n)` maps a random `u32` to `0..n`:

```rust
use linterna::fixed::{rand, rand_below};

fn init(config: &Config, seed: u32) -> Result<State, ConfigError> {
    // Each of 64 cells holds a rock with a 30 percent chance, the same for the same seed.
    let rocks: Vec<bool> = (0..64)
        .map(|cell| rand_below(rand(seed, 0, cell, 1), 100) < 30)
        .collect();
    // ...
}
```

The same four numbers always give the same result, so pass a different `stream` for each kind of draw and a different `id` for each thing drawn.

Inside a tick, `ctx.seed()` gives the same seed `init` received (inside a `Shell`, the current run's), so generation that happens mid-run, such as building the next floor when the player takes the stairs, can use `Rng::new(ctx.seed() ^ floor)` or `rand(ctx.seed(), floor, cell, 1)` without keeping the seed in the state. A daily run that seeds its course from the date in `init_launched` (see "Daily runs" below) should keep that course seed in its state, since the launch context is not available in `tick`.

## Light and background

Two optional `Game` methods set the scene's base look. `background` is the colour wherever nothing is drawn (`None`, the default, keeps the renderer's). `ambient` is the world's base light level, from 0 (dark) to 255 (full daylight, the default):

```rust
fn background(_state: &State) -> Option<Color> {
    Some(Color::Black)
}

fn ambient(_state: &State) -> u8 {
    40
}
```

By default the level multiplies the world's light in linear terms, so it darkens much less than its number suggests: ambient 64 shows a white floor at about half brightness (sRGB 137), and ambient 40 at about 43 percent. For levels that read as they look, call `plan.ambient_scale(AmbientScale::Perceptual)` in `Game::render` (from `linterna::game::render`): ambient 64 then shows a white floor at sRGB 64, a quarter of daylight, and camera and target `ambient` overrides follow the same scale. Lights add over it unchanged. The default stays linear so games made before it keep their look exactly; a game that switches should lower nothing and raise its ambient, since the same number is now darker.

```rust
fn render(_state: &State, plan: &mut RenderPlan) {
    plan.ambient_scale(AmbientScale::Perceptual);
}
```

With a low ambient level, `DrawItem::Light` brightens the world around a point. `intensity` 255 is full strength, and the light fades smoothly to nothing at `radius` (in world units). Lights add up, to at most full daylight. A light may be any colour, `Color::Rgba(..)` included, whose alpha scales its strength. Sprites with normal maps (see assets) are shaded by how their surface faces each light; `plan.light_height(Fx::ratio(3, 4))` sets how high lights stand above them, as a fraction of each light's radius (one half by default, `1/16` to `4`). Give each light a stable id like any other item:

```rust
out.push(
    10,
    false,
    DrawItem::Light {
        center: state.player,
        radius: Fx::from_int(5),
        color: Color::Yellow,
        intensity: 200,
    },
);
```

The `warren` game repository lights a dark cave this way: a black background, a low ambient level, a lantern on the player and a coloured lamp on each guard.

### Normal-mapped lighting

A normal map gives a flat sprite relief: each texel says which way that pixel of the surface faces, and every light then brightens the pixels facing it and darkens those turned away. Tiles are atlas sprites, so they take normal maps the same way.

**Authoring a normal map.** Draw or generate it at the same size as the image, frame for frame (Laigter, SpriteIlluminator and Aseprite normal-map palettes all work). It is tangent space with green up (the "OpenGL" convention): red is right, green is up, blue is toward the viewer, and each byte is read as `(v - 128) / 127`, so `(128, 128, 255)` is a surface facing straight out. A tool that exports "DirectX" normal maps has green down; flip its green channel. The normal map's alpha is ignored (the image's own alpha decides what is drawn).

**Listing it in `assets.json`.** For a PNG, name the normal map beside the image; for an Aseprite file, draw the normals on their own layers and name them, and the colour image leaves them out:

```json
{
  "images": {
    "wall": { "path": "art/wall.png", "frame": [16, 16], "normal": "art/wall_n.png" },
    "hero": { "path": "art/hero.aseprite", "normal_layers": ["normals"] }
  }
}
```

Run `cargo xtask assets <game>` as usual. Nothing changes in your code: `sprites::WALL` and `sprites::HERO` draw exactly as before, and the renderer finds each normal map itself (`ATLAS.normal_of(WALL)` returns it if you want to check). Adding or removing a normal map changes the generated atlas, so rebuild; editing the pixels of one already listed redraws while the game runs, like any other art.

**What gets shaded.** World `Sprite`, `SpriteRect` and `SpriteEx` items whose image has a normal map, particles drawn as those sprites included, with or without a material. `flip_x`, `flip_y` and the angle of a `SpriteEx` turn the normals with the picture, so a mirrored or rotated sprite is still lit from the right side; `scale` does not change them. Everything else (fills, shapes, text, polygons, meshes, skeletons, targets) is lit flat, and an item drawn over a mapped sprite with the normal `BlendMode::Alpha` hides the relief beneath it, while one drawn with `Add`, `Multiply` or `Screen` (a spark, a glow) leaves it. The ambient level has no direction, so only lights shade relief.

**Tuning.** How strongly relief shows depends on how high lights stand above the surface: `plan.light_height(..)` in `render`, a fraction of each light's radius from `1/16` to `4` (one half by default). A low light rakes across the surface and shows strong relief; a high one shades gently. A face turned toward a light gets up to twice the light a flat pixel would, one turned away gets none, and a flat texel gets exactly what an unmapped sprite gets.

```rust
fn render(_state: &State, plan: &mut RenderPlan) {
    plan.light_height(Fx::ratio(1, 4)); // low lights: strong relief
}

fn draw(state: &State, out: &mut DrawList) {
    // A wall with a normal map, lit by a torch; nothing here is specific to normal maps.
    out.push(1, false, DrawItem::Sprite {
        center: state.wall,
        half: Vec2Fx::new(Fx::from_int(1), Fx::from_int(1)),
        sprite: sprites::WALL,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    });
    out.push(2, false, DrawItem::Light {
        center: state.torch,
        radius: Fx::from_int(6),
        color: Color::Rgba(Rgba::rgb(255, 180, 90)),
        intensity: 220,
    });
}
```

Shading needs a low ambient level and at least one light, like all lighting; in full daylight, or in a frame with no normal-mapped sprite on screen, the renderer skips the extra work entirely and draws exactly as without normal maps. It runs on every backend, WebGL2 included. There is no specular highlight (shiny surfaces) yet.

### Occluders and cast shadows

Lights pass through everything by default, so existing games keep their exact look at zero extra cost. To make walls block light, emit world-space `DrawItem::Occluder` items and opt individual lights in with `DrawItem::LightEx { shadows: true, .. }`.

An occluder is either a closed convex polygon (`OccluderShape::Polygon`, with `OccluderShape::rect(half)` for axis-aligned boxes) or a list of line segments (`OccluderShape::Segments`), with vertices given as fixed-point offsets from `origin`. For a tile room, `world::draw_tile_occluders` turns solid tiles in a rectangle into merged exterior wall edges (omitting interior seams between adjacent solid tiles, so a 20-tile wall becomes 4 edges instead of 80):

```rust
use linterna::prelude::*;
use linterna::world::{TileCoord, TileMap, draw_tile_occluders};

fn draw_room_lighting(map: &TileMap, torch: WorldPos, out: &mut DrawList) {
    // Merge solid tile walls inside the room bounds into one DrawItem::Occluder.
    let _ = draw_tile_occluders(
        map,
        TileCoord { x: -8, y: -6 },
        TileCoord { x: 8, y: 6 },
        100,
        out,
    );
    // Opt a pillar in with a rectangular polygon occluder.
    out.push(
        101,
        true,
        DrawItem::Occluder {
            origin: WorldPos::from_units(Fx::from_int(2), Fx::ZERO),
            shape: OccluderShape::rect(Vec2Fx::new(Fx::ratio(1, 2), Fx::ratio(1, 2))),
        },
    );
    // Opt the torch into 2D cast shadows; plain DrawItem::Light keeps the unshadowed path.
    out.push(
        102,
        false,
        DrawItem::LightEx {
            center: torch,
            radius: Fx::from_int(7),
            color: Color::Orange,
            intensity: 240,
            shadows: true,
        },
    );
}
```

Use `world::draw_tile_occluders_where` when light blocking differs from solidity (for example `|t| t.opaque` for glass walls). Occluders are draw output only and never feed back into simulation state or state hashes.

Per-frame limits keep rendering bounded. Shadows go to the first 16 shadow-casting lights that have an occluder edge within their radius (`render::frame::MAX_SHADOW_LIGHTS`); lights past that render without shadows rather than failing. A frame keeps at most 2048 occluder edges (`render::frame::MAX_OCCLUDER_EDGES`); a frame that draws more renders all its lights without shadows, since a partial set of walls would leak light, so pass `draw_tile_occluders` the tiles around the camera rather than the whole map (one call scans at most `world::MAX_OCCLUDER_TILES`, a 1024 by 1024 region). On `Quality::Full`, shadow edges get a soft penumbra; on `Quality::Reduced` (WebGL2, iOS and Android by default), shadows are hard only.

Each shadow-casting light costs two extra render passes, which adds up on phones and Apple GPUs, so give shadows to the few lights that need them. A light touching an occluder (on a wall face or a corner) is not blocked by the edges it touches, but a closed polygon or a tile wall still blocks it through its other faces; for a single-segment wall, keep torches a little off the line. A light inside a closed polygon is blocked on every side and lights only the polygon's inside.

## Colour vision filters

Any game can offer colour-blind players a filter with one call. `ColorFilter` (in `linterna::game::render`) is `Off`, correction for `Protanopia`, `Deuteranopia` or `Tritanopia`, the same three simulated (`SimulateProtanopia` and so on, for checking your own game's colours), or `HighContrast`. Keep the player's choice in your config, where it is saved with the rest (in JSON it reads `"off"`, `"protanopia"`, `"simulate_tritanopia"` and so on), and pass it to the render plan in `Game::render`:

```rust
use linterna::game::render::{ColorFilter, RenderPlan};

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Config {
    pub color_filter: ColorFilter,
}

fn render(state: &State, plan: &mut RenderPlan) {
    plan.color_filter(state.config.color_filter);
}
```

`plan.color_filter` adds the filter to the end of the Final post stage, so it covers everything, the HUD too; call it after any `post` of your own. `Off` adds nothing. For an options screen, `ColorFilter::ALL` lists every filter in a fixed order. Like every post pass it is presentation only: it never changes a hash or a replay, and screenshots and the web player show it as the window does. For part of the effect, add `PostPass::ColorFilter { filter, strength }` yourself, with `strength` from 0 to 255. The simulations use the published matrices of Machado, Oliveira and Fernandes (2009) and the corrections daltonize after Fidaner, Lin and Ozguven (2005); `crates/render/src/post/color.rs` has the details.

## Screen space

`out.push(...)` places an item in the world, under the game's `View`. `out.push_in(Space::Screen, ...)` places it on a fixed virtual screen instead, for scores and menus that stay put while the camera moves. The screen is `linterna::game::SCREEN_SIZE`, 1280 by 720 units with one unit per virtual pixel (a portrait game uses 720 by 1280; see below), the origin at the top left and y pointing down (the world's y points up). It is scaled to the window with letterboxing, and screen items draw above every world item. Lights and the ambient level do not affect them. There is no per-item "unlit" flag: something that must stay fully lit on a dark field (a pickup, a HUD) goes in screen space, converting its world position to the screen yourself if it moves with the world.

```rust
// A score 64 pixels from the left and 40 down from the top.
out.push_in(
    Space::Screen,
    20,
    false,
    DrawItem::Number {
        pos: WorldPos::from_units(Fx::from_int(64), Fx::from_int(40)),
        value: state.coins,
        digit_height: Fx::from_int(32),
        color: Color::White,
    },
);
```

## Portrait games and phones

A game picks its virtual screen with `const SCREEN: Screen`. The default is `Screen::LANDSCAPE` (1280 by 720, as above); `Screen::PORTRAIT` is 720 by 1280 for phone games held upright. Everything in screen space (draw items, widgets, toasts, captions, touch controls and pointer positions) then uses the portrait screen's pixels, with the origin still at the top left.

```rust
impl Game for MyGame {
    const SCREEN: Screen = Screen::PORTRAIT;
    // ...
}
```

The runner places the screen in the window or display as a frame of the right shape. On a phone it fills the width inside the safe area and sits at the bottom, above the home indicator, so thumbs reach it; elsewhere it is centred. A portrait screen bleeds: screen items drawn past the frame show in the bars around it, so a backdrop drawn larger than the screen fills a tall phone edge to edge. Widgets and taps stay inside the frame. `DrawCtx::screen` tells `draw_with` how much of the screen is visible on this device, if the game wants to fill it.

Make every tap target at least 44 points (`Screen::PORTRAIT.points(44)`, 100 virtual pixels) and keep it 16 points (`points(16)`, 37 pixels) in from the frame's edges, clear of rounded corners. Touch areas already grow to the screen's `touch_target` (100 on the portrait screen) where there is room. A desktop window for a portrait game opens tall, and screenshots, `game-capture` and the agent capture a portrait game at 720 by 1280 unless given another size. In tests, `Screenshots::set_device(insets, phone)` captures as a phone with insets.

A game that is played with the mouse (cards, boards, drag and drop) sets `const TOUCH: TouchMode = TouchMode::Pointer` and gets no on-screen touch controls. Its first finger down moves the pointer and holds the left mouse button until it lifts, so `Inputs::mouse` reads the same with a finger as with a mouse, on iOS and in a phone or tablet browser alike. Other fingers are ignored while one is down, unless the game sets `TouchMode::PointerAndPinch`, where two fingers moving apart or together turn the mouse wheel; a tap that lands and lifts inside one frame is still pressed for that frame; the finger lifts when the app loses focus, goes to the background or the page is hidden, and when the browser cancels the touch. In the browser the canvas takes `touch-action: none`, so fast taps and drags never zoom or scroll the page, and the browser's own compatibility mouse events are dropped so a tap is never counted twice. A game that leaves `TOUCH` at `TouchMode::Controls` keeps the stick, buttons and gestures it had, and its player can move, resize, fade and swap them on a screen that holding Start for two seconds, or `ctx.adjust_touch_controls()`, opens. A game that draws its own buttons (`DualControls`, `Pinball`) gets the same by drawing them at `DrawCtx::touch_controls` and setting `TOUCH_ADJUST` to true.

`TouchMode::Fingers` works as `Pointer` and also gives the game up to five fingers in `Inputs::fingers`; `Touches` says which landed, are held or lifted. `const MOTION: bool = true` fills `Inputs::motion` from a phone's sensors, which `Tilt` and `Shake` turn into a stick and a shake. It is `None` wherever there is no sensor or permission, so a game must be playable without it. `ctx.haptic(Haptic::Success)` plays one of nine named taps. An iPhone game needs `motion = "why"` under `[package.metadata.linterna]`, a web page needs `https`, and an Android project generated before these existed must be generated again. It has been tried on one iPhone 17 Pro, and not on an iPad, on Android or in a phone's browser; the Kotlin has been compiled and never run. `samples::phone` is made to check a phone with: `cargo xtask ios samples --xcode --out <folder>`, `cargo xtask android samples --run`, or `cargo run -p samples --bin samples` on a desktop. The site's pages "Touch modes" and "Tilt, shake and haptics" have the details. `const FACE: bool = true` fills `Inputs::face` with the player's gaze, blinks and head on an iPhone or iPad with face tracking, with `camera = "why"` in the same table; the site's page "Eyes and face" has a complete example.

`samples::portrait` is a complete example: a title menu, a round with a pause button in the top corner, and a settings dialog, with goldens on three devices in `crates/samples/tests/portrait_ui_matches_goldens.rs`. Play it with `cargo run -p samples --bin portrait`.

## Test it

A `Session` runs the game without a window. A new game starts with `tests/coin_rush.rs`, checks that hold for any game (the same inputs give the same hash, the config survives JSON, the default matches `coin_rush.json`); the starter's own coin tests are not copied, so nothing turns false as your gameplay changes. Add your gameplay tests in new files. The pattern:

```rust
use linterna::prelude::*;
use coin_rush::{Config, CoinRush};

#[test]
fn the_same_inputs_give_the_same_game() {
    let mut right = Inputs::default();
    right.players[0].axis = [1, 0];
    let play = || {
        let mut session = Session::<CoinRush>::new(Config::default(), 7, 60).unwrap();
        for _ in 0..300 {
            session.step(&right);
        }
        session.hash()
    };
    assert_eq!(play(), play());
}
```

A `Session<G>` (in the prelude) is everything a test needs:

| Method | What it does |
|---|---|
| `Session::new(config: G::Config, seed: u32, snapshot_every: u32) -> Result<Session<G>, ConfigError>` | Starts at tick 0, keeping a snapshot every `snapshot_every` ticks for `seek` (60 is a good default). |
| `Session::from_json(config: serde_json::Value, seed, snapshot_every) -> Result<Session<G>, SessionError>` | The same from config JSON, such as a config file's text parsed. |
| `step(&mut self, inputs: &Inputs) -> StateHash` | Runs one tick and returns the new hash. |
| `state(&self) -> &G::State` | The state now. `state_json()` gives it as JSON. |
| `with_state<R>(&mut self, edit: impl FnOnce(&mut G::State) -> R) -> R` | Changes the state directly to set up a situation, and returns what `edit` returns. |
| `edited_at(&self) -> Option<u32>` | The first tick `with_state` changed, if any. |
| `tick_index(&self) -> u32` | Ticks run so far. |
| `hash(&self) -> StateHash` | The hash of the state now. |
| `events(&self) -> &[Event]` | What `ctx.emit` sent during the last tick. |
| `seek(&mut self, tick: u32) -> Result<StateHash, SessionError>` | Goes back (or forward again) to any tick already run. Stepping after seeking back replaces the future. |
| `record(&self) -> GameReplay` | The run as a replay; `linterna::game::replay::verify::<G>(&replay)` re-runs one and reports the first tick that differs. |

`Inputs::default()` is every player idle. Set an axis with `inputs.players[0].axis = [1, 0]` and hold a button with `inputs.players[0].buttons = buttons::ACTION`. Inputs say what is held on that tick, so for a single press of a game that reacts to presses (with `ButtonEdges`), step once with the button and once without. `with_state` puts the game in a situation without playing up to it; with the starter's state:

```rust
#[test]
fn touching_the_coin_collects_it() {
    let mut session = Session::<CoinRush>::new(Config::default(), 1, 60).unwrap();
    let coin = session.with_state(|state| {
        state.coin = state.player; // put the coin under the player
        state.coin
    });
    session.step(&Inputs::default());
    assert_eq!(session.state().coins, 1);
    assert_ne!(session.state().coin, coin, "a new coin appears elsewhere");
    assert_eq!(session.edited_at(), Some(0));
}
```

An edit drops the recorded ticks after it, and a replay saved afterwards verifies only up to the edited tick, because replays start from the config.

## Debug a run

When a test (or a bot) does something you did not expect, do not copy the test and add `println!`. Record both runs and let the engine name the first difference. Everything is in `linterna::game::trace` and works on any `Session`:

```rust
use linterna::game::trace::{Bot, Trace, compare_runs, diff_runs, session_with};
use linterna::prelude::*;

// A bot is any `FnMut(&State) -> Inputs`, or a struct with `impl Bot<MyGame>`. Keep one per game in `src/bot.rs`.
let mut bot = |s: &State| walk_towards(s.coin);

// 1. Record a run: the state hash, the fields you name (JSON pointers) and the events of every tick.
let mut session = Session::<MyGame>::new(Config::default(), 11, 120).unwrap();
let mut trace = Trace::new(&["/score", "/player/x"]);
trace.run(&mut session, &mut bot, 3000);
trace.first_event("destroy", None); // the tick a `ctx.emit("destroy", ..)` first happened, or None

// 2. A/B without editing a source file: patch the config as JSON.
let base = Config::default();
let mut a = session_with::<MyGame>(&base, &[], 11).unwrap();
let mut b = session_with::<MyGame>(&base, &["+/crates/-={\"x\":160}".into()], 11).unwrap();

// 3. Run both in lockstep. It stops at the first tick the hash or events differ and returns the whole-state diff there.
if let Some(d) = compare_runs(&mut a, &mut bot, &mut b, &mut bot, 3000).unwrap() {
    println!("{}", serde_json::to_string_pretty(&d).unwrap()); // tick, both hashes, changed pointers, events
}
```

- `compare_runs` needs no watches: its `state` lists every field that differs at the first divergent tick. Use it first.
- `diff_runs(&trace_a, &trace_b)` compares two traces you recorded earlier (or in different processes); `.summary()` is one line for an assert message. A hash that differs while `fields` is empty means the difference is in a field you did not watch.
- Patches: `"/n=2"` sets, `"+/list/-=<json>"` appends (an index inserts, an object path adds a field), `"-/list/3"` removes. They edit the config JSON, so they reach what the config holds. For level data held in the state, set up each session with `session.with_state(|s| ...)` before comparing.
- Events are what your game sends with `ctx.emit(kind, id, value)`. Emit one for each thing a debugger would ask about (`spawn`, `destroy`, `hit`, `pickup`) and `first_event` and the event lists answer "did it ever happen, and when".
- Two runs of the same game, seed and inputs always match, so a difference is always a real difference in config, state edit or bot.

## Screenshots without a window

`linterna::screenshot` draws a session's current state to a PNG with no window, through the composer the window uses, with the game's render plan and shaders, background and ambient light. It works for any game, from its own tests or examples, with no registration:

```rust
use linterna::screenshot::{SIZE, Screenshots, save_png};
use std::path::Path;

save_png(&session, SIZE, Path::new("shots/start.png"))?; // one shot, 1280x720

let mut shots = Screenshots::new()?; // keep one for several shots: it opens the GPU once
for n in 0..4 {
    for _ in 0..60 {
        session.step(&Inputs::default());
    }
    shots.save_png(&session, [640, 360], Path::new(&format!("shots/second-{n}.png")))?;
}
let pixel = shots.image(&session, [320, 180])?.pixel(10, 10); // or read the pixels: [r, g, b, a]
```

The world is framed by the game's `view` at the image's aspect, and screen-space items by the 1280x720 virtual screen, as in a window of that size. It needs a GPU (any Metal, Vulkan or DirectX device, or a software one such as lavapipe) and fails with the reason when there is none. A `cargo run --example shots` in your crate is a good home for it.

A replay becomes a clip the same way: `linterna::clip::save_gif::<MyGame>(&replay, &ClipSpec { from: 0, to: 600, every: 2, size: [640, 360] }, path)` draws the state after ticks 0, 2, 4, ... 600 into a looping animated GIF (`save_png_sequence` writes `tick-NNNNNN.png` files instead). It steps the replay from tick 0 and stops with the tick if a hash no longer matches, holds one frame at a time, and allows 600 frames of at most 1920 pixels a side. GIF delays are in hundredths of a second with a floor of 2, so every tick at 60 Hz plays at 50 frames a second; `every: 2` keeps real time. It comes with the facade's `window` feature, on by default. From the command line, `cargo xtask clip <game> <replay.json> --to 600` runs the game's own binary headlessly (as `screenshots --app-store` does) and writes `dist/clips/<replay>.gif`; `--from`, `--every` (default 2), `--size` (default 640x360), `--out` and `--png` change it.

## Watch a run

A game listed in `crates/app/src/registry.rs` (or, in a game's own repository, in its `cargo xtask` catalog, with `cargo xtask` in place of `cargo run -p app --bin linterna --`) can be recorded and played back in a window, with sound:

```sh
cargo run -p app --bin linterna -- game-run pong --ticks 3600 --record run.json
cargo run -p app --bin linterna -- play pong --replay run.json --speed 2
```

`linterna play <game> --config file.json` also reloads the config file when it changes.

Press F9 while playing to save a bug report: a folder in `bug-reports/` with the run's replay, the state, a screenshot and a README. Anyone can watch the replay to see exactly what happened, and a test can load it to check a fix. `linterna::play(config).bug_reports(None)` turns the key off.

### Moment links

A moment link opens the web build at an exact tick of a recorded run, paused there: `index.html#moment=1&tick=1800&end=<hash>&run=<data>`. The link carries the run's config, seed and inputs (deflated, base64url, in the fragment, which browsers never send to a server) and the state hash the run ends on. The Pong page's "Copy link to this moment" button copies a link to whatever tick it shows, in play or in playback, and Play and Pause resume and stop it. Opening a link re-runs the whole run and says whether it reaches its claimed end hash (`valid`), the base for checked speedrun boards. A run too large for 8000 characters is linked by a file name instead (`&file=pong-<hash>-<ticks>-<digest>.json`, fetched from `replays/` next to the page); hosting those files is a `game::moment::ReplayStore` adapter's job. A run whose launch context holds a saved profile is never linked. In code: `web::moment::link_of(&session)`, `web::open_moment(game, fragment, file_text)` and, for any host, `game::moment::{link, open, run_of}`. The format is in `docs/superpowers/specs/2026-12-17-moment-links-and-rewind-design.md`.

### Rewind and branch

In a debug build (and a web build with the `web` crate's `rewind` feature), F6 pauses the game and opens a scrub bar over the last 30 seconds. Left and Right move a tick (a second with Shift held); F6 or Enter plays on from there, and the input from then on replaces the old future: a new branch, exactly as a fresh run with the same inputs would play. The old future goes on as a ghost; a game shows it by returning one world position (the player, the ball) from `Game::ghost`. Release builds have rewind only with `linterna`'s `rewind` feature.

## From bug report to failing test

A bug report folder also holds `bundle.json`: the replay, the tick F9 was pressed at, the state hash there, the game's name and version (`Game::VERSION`; set it to `env!("CARGO_PKG_VERSION")`), the engine version and an optional `note` you can fill in by hand. One command checks that it reproduces bit for bit on your current build and writes a regression test from it:

```sh
cargo xtask repro bug-reports/dodge-t812 --package samples
```

The bundle path is the report folder or its `bundle.json`, relative to the repository root unless absolute. A report folder from before bundles (only `replay.json`) or any saved replay works too, as a report at its last tick (for an old report taken after seeking back, that is the last recorded tick, not the one on screen). The command runs the package's binary (the one named like the game, else like the package; pick another with `--bin`) without opening a window, and writes `crates/samples/tests/bug_dodge_t812.rs` and `crates/samples/tests/data/bug_dodge_t812.json`, never overwriting a file (a taken name gets `_2`, `_3`, ...). If the report no longer reproduces, it names the first tick whose state differs and writes nothing.

That test has two parts. `dodge_t812_reproduces` pins the state hash the report recorded; it changes when the game's behavior does, so delete or re-pin it with the fix. `dodge_t812_expected_behavior` fails until you replace its failure with what should have happened at that tick.

Better, say what should have happened up front, as a replay query (a JSON pointer into the state, an operator `==`, `!=`, `<`, `<=`, `>` or `>=`, and a JSON value; ordered comparisons take integers):

```sh
cargo xtask repro bug-reports/dodge-t812 --package samples --expect "/alive == true"
```

The test then asserts the query at the report tick, so it fails now with the reason (`dodge bug report at tick 812: expected /alive == true, but /alive is false`) and passes once the bug is fixed. The command says whether it fails now and warns when the query already holds. Run it like any test:

```sh
cargo test -p samples --test samples_tests bug_dodge_t812
```

The test loads the bundle and steps its recorded inputs without comparing the recorded hashes, so it still runs after your fix changes the game. `crates/samples/tests/bug_dodge_t120.rs` is a committed example. A crate whose tests are merged into `tests/suite/main.rs` gets the new module added there. The generated test uses the `linterna` facade (`linterna::repro`), so a crate that does not depend on it needs `linterna` as a dev-dependency. The test names the game type by `std::any::type_name`, its defining path; a game type defined in a private module and re-exported, or defined in a binary, needs that line edited. If the binary exits without writing a test (it does not play through `linterna::Play::run`, or was built without its `window` feature), the command fails and says so. A query that can never hold at the report tick, because its pointer is not in the state or because `==` compares with a value of another JSON type (`/alive == 1` for a boolean), is refused rather than written as a test that would fail even after the fix. Because the test steps the recorded inputs without checking hashes, a change to the game before the report tick can steer the run away from the bug, and the test then passes while the bug is still there: when a `--expect` test turns green, watch the report's replay (`linterna play <game> --replay replay.json`) to check that the run still reaches the situation it reported and that the fix is what made the test pass. A report folder written from a session whose state was edited (a loaded save, say) holds `no-bundle.txt` instead of `bundle.json`, saying why, and `repro` refuses it.

An agent does the same in one call: the `repro` command of `linterna repl` and `linterna mcp` takes `path` (the report folder or bundle), optional `tests` (the folder to write into, default `tests`, inside the server's root) and optional `expect`, and answers with whether the report reproduced, the files it wrote and whether the test fails now:

```json
{"command": "repro", "path": "bug-reports/dodge-t812", "tests": "crates/samples/tests", "expect": "/alive == true"}
```

In code, `linterna::repro` has the same pieces: `BugBundle`, `reproduce` and `check`, and `state_at`, `hash_at` and `expect`, which generated tests call.

## Asking questions of a replay

A saved replay can answer questions without anyone watching it: where the player was stuck, every tick the score changed, why an enemy turned left at tick 1200. The `query` command of `linterna repl` and `linterna mcp` re-runs the replay from tick 0, checks every tick against the recording (a query never changes the simulation, and a replay that no longer matches answers nothing) and answers each question with ticks and values plus a one-line summary per question:

```json
{"command": "query", "path": "run.json", "questions": [{"name": "stuck", "stuck": {"pointer": "/player/pos", "seconds": 5}}, {"name": "score", "changed": "/scores"}]}
```

A question is one of `changed`, `stuck`, `when`, `events`, `values` and `probes`, with optional `from` and `to` ticks around them all; `docs/AGENT-INTERFACE.md` lists each one's fields and answer. A reported tick is the one `load` opens, so `load` at a match's tick shows that moment.

What the state does not hold, such as what an enemy saw before it chose, a game publishes as a probe. `ctx.probe(kind, id, closure)` names the decision (`"wanderer.step"`), which one made it (the wanderer's index) and a closure building its JSON. The closure runs only while a query asks about that probe; in play, tests and every other run the call does one check and nothing else, and a probe is never hashed or recorded. Lantern's wanderers do this:

```rust
let to = wanderer_step(&s.maze, at, came_from, target, r);
ctx.probe("wanderer.step", i as u32, || {
    json!({"at": at, "came_from": came_from, "target": target, "roll": r, "chose": to})
});
```

`json` is `linterna::game::probe::json` (the `serde_json` macro), so a game needs no other dependency for it. A probe must only read: capture shared references and touch no global or interior-mutable state. A probe that changes the state makes the query fail as a replay that no longer matches. Ask for `{"probes": {}}` to see every kind a game probes, then narrow by `kind` and `id`.

## The debug overlay

Every game gets a debug overlay for free. Press F3 in the window or the web player to show a small panel in the top-left corner with the frame time (median and 99th percentile), the time one sim tick takes, ticks run per second, the number of items the game drew, the current tick and the first eight hex digits of the state hash. Press F3 again to hide it. `linterna::play(config).debug_overlay(true)` starts it shown.

The overlay is drawn on top of a copy of the frame's draw list and never touches the session, so it changes no state hash, recorded input, replay or capture. F3 itself never reaches the game. A game that wants F3 for itself turns the key off with one line in its `Game` impl:

```rust
impl Game for CoinRush {
    // ...
    const DEBUG_OVERLAY_KEY: bool = false;
}
```

The same numbers are there without a window: `linterna::runtime::overlay::OverlayStats` gives the panel's lines with `lines()` or one line with `describe()`.

A second line under the panel shows frames per second and where a frame's time goes: the sim ticks it ran, its drawing (the game's draw after each tick, then building and presenting the frame) and the audio player, each the median over recent frames. Headless, `OverlayMeter::times()` gives them as `linterna::runtime::overlay::FrameTimes`. A game with `Game::FRAME_COST` gets a third line with the time the graphics card works on a frame, where it can be measured. The web player always starts with the overlay hidden; F3 shows it there.

## Profiling and the developer console

To see which part of `tick` or `draw` is slow, mark named sections with `ctx.scope` in `tick` and `out.scope` in `draw`. Scope names are `&'static str`, and scopes nest arbitrarily:

```rust
fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
    ctx.scope("physics", |ctx| {
        ctx.scope("broadphase", |_| update_grid(state));
        step_bodies(state, inputs, ctx);
    });
    ctx.scope("ai", |ctx| step_ai(state, ctx));
}

fn draw(state: &State, out: &mut DrawList) {
    out.scope("world", |out| draw_world(state, out));
    out.scope("hud", |out| draw_hud(state, out));
}
```

The `game` crate never reads a clock itself. The desktop window and web player supply a monotonic clock out of band through `game::profile::ScopeRecorder` and `Session::step_profiled` / `DrawList::with_profiler`, wrapping each tick in `"tick"` and each draw in `"draw"` within one shared `ScopeRecorder` per tick. Headless sessions, replays, tests and agent tools attach no recorder, so every `scope` call is a single null-pointer check and records nothing. Timings never enter state, `TickEvents`, state hashes, recorded inputs, replays or captures. Up to `game::profile::MAX_SCOPES_PER_TICK` (256) scopes are stored in one `ScopeRecorder` (so after the runner's `"tick"` and `"draw"` wrappers, 254 slots remain as a shared combined budget for game scopes across `tick` and `draw` together, not 254 each); extra scopes are counted in `TickProfile::dropped` and not stored.

With the debug overlay shown (F3), press F4 to switch between the stats panel and the profiler view: the slowest scopes by median and 99th percentile over recent ticks, nested, with each scope's share of the tick. Headless, `linterna::runtime::profiler::Profiler` aggregates ticks and returns a `ProfilerSummary` with `lines()` and `describe()`, matching `OverlayStats`.

To inspect a timeline in `chrome://tracing` or Perfetto, export the last N recorded ticks as Chrome Trace Event JSON (`ph: "X"` complete events in relative microseconds) via `linterna::runtime::trace::to_chrome_json` or `write_chrome_trace`, or from the console with `trace <ticks> <path>`.

Press Backquote (`` ` ``) in the desktop window or the web player to open the developer console at the bottom of the screen. Like the overlay, it draws on a copy of the frame's draw list and never touches the session. While it is open, keyboard input goes to the console and game controls (keys, pointer buttons/wheel, and gamepad buttons/axes) are suppressed; press Backquote or Escape to close it and return input. Up and Down arrows step through command history, and recent output lines scroll above the input line. A game that uses Backquote itself disables the console key with one line in its `Game` impl:

```rust
impl Game for CoinRush {
    // ...
    const DEV_CONSOLE_KEY: bool = false;
}
```

Built-in commands are all runner-side and read-only so they never invalidate replays: `help`, `overlay [on|off]` (toggle or set the debug overlay), `profile [on|off]` (toggle or set the profiler view), `hash` (current tick and full 16-hex state hash), `state <json-pointer>` (value at an RFC 6901 pointer in the state's JSON, as `game::query` reads it; use `state ""` for the root's top-level keys or array length), `trace <ticks> <path>` (write Chrome trace JSON), and `save-replay <path>` (write the session's replay JSON). Double-quote arguments containing spaces (for example `save-replay "my replay.json"` or `state "/my key"`). State-mutating commands are out of scope because they would break replays, and `pause`, `resume`, `step` and `speed` are omitted because the windowed and web runners do not have a runner-side paused-stepping or time-scaling path. In the web player, `trace` and `save-replay` print that they are not available on the web.

## Achievements and high scores

A game declares its achievements and high-score tables as fixed lists and reports them from `tick`. The reports are events, like sounds and rumble, so they never change the state, a hash or a replay. The window, the iPhone and iPad app and the web player record them on the device, show a toast when an achievement unlocks, and keep them between runs. Headless runs, replays and the agent tools never write anything.

```rust
use linterna::game::progress::{Achievement, ScoreTable};

static ACHIEVEMENTS: [Achievement; 3] = [
    Achievement::new("first-coin", "First coin", "Pick up a coin."),
    Achievement::new("vault", "The vault", "Find the hidden vault.").hidden(),
    Achievement::new("hoarder", "Hoarder", "Pick up 1,000 coins in all.").target(1000),
];
const FIRST_COIN: u32 = 0; // the index in ACHIEVEMENTS
const VAULT: u32 = 1;
const HOARDER: u32 = 2;

static TABLES: [ScoreTable; 2] = [
    ScoreTable::new("coins", "Most coins", 10),
    ScoreTable::new("fastest", "Fastest vault", 5).lower_is_better(),
];
const MOST_COINS: u32 = 0;

impl Game for CoinRush {
    // ...
    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        if state.picked_up_a_coin {
            ctx.unlock(FIRST_COIN);       // harmless to report again
            ctx.add_progress(HOARDER, 1); // a count kept across runs; unlocks at 1,000
        }
        if state.in_vault {
            ctx.unlock(VAULT);
        }
        if state.run_just_ended {
            ctx.submit_score(MOST_COINS, state.coins as i32);
        }
    }

    fn achievements() -> &'static [Achievement] {
        &ACHIEVEMENTS
    }

    fn score_tables() -> &'static [ScoreTable] {
        &TABLES
    }
}
```

`ctx.progress(id, value)` reports a value reached instead of an amount to add, such as the best combo in a run; the save keeps the highest. Progress stops at the target and unlocks the achievement there, and an achievement without a target only unlocks. The `id` strings are what the save keeps, so never change one once the game ships; the lists themselves can be reordered or grown.

Each table keeps its best `size` scores, best first. A score equal to one already in the table ranks below it, so whoever reached a score first keeps the higher place, and a score that only ties the last place does not get in.

On the desktop and on iOS the record is the `linterna-progress.json` save slot in `saves/` inside the game's data folder (`linterna::data_dir`); `linterna::play(config).progress_saves(Some(dir))` keeps it elsewhere and `.progress_saves(None)` keeps nothing. `linterna play` keeps it in `saves/` beside the config, with the shell's save slots. The web player keeps it in the browser's `localStorage` under `linterna.progress.<game>`. A record that cannot be read is moved aside (to `linterna-progress-unreadable.json`, or the same key with `.unreadable` added), reported, and play starts a new one.

To show the table or the list, draw them in `draw_with`, which the window, the iPhone and iPad app and the web player call with a `DrawCtx`: the `platform` and safe `view` that `draw_on` and `draw_in` get, and `record`, the device's saved achievements and high scores, read-only. Drawing is not simulation, so reading the record there changes no state, hash or replay; `tick` never gets it. A replay draws the record as it was loaded, and headless screenshots draw with an empty one. Keep the game's other drawing in `draw` (or `draw_on`, `draw_in`) and draw it first with `ctx.draw_without_record::<Self>`, which picks the one the runner would have called:

```rust
use linterna::game::progress::{DrawCtx, Record};

impl Game for CoinRush {
    // ...
    fn draw_with(state: &State, ctx: &DrawCtx, out: &mut DrawList) {
        ctx.draw_without_record::<Self>(state, out);
        if !state.on_title_screen {
            return;
        }
        for (place, entry) in ctx.record.scores("coins").iter().enumerate() {
            draw_line(out, place, format!("{}. {}", place + 1, entry.score));
        }
        for (n, a) in ACHIEVEMENTS.iter().enumerate() {
            let mark = if ctx.record.is_unlocked(a.id) { "[x]" } else { "[ ]" };
            draw_line(out, 12 + n, format!("{mark} {}", ctx.record.shown_title(a))); // ??? while hidden
        }
    }
}
```

`ctx.record.progress(id)` gives an achievement's progress for a bar. A game that does not override `draw_with` draws exactly as before. Under `Shell`, the game's `draw_with` gets the record while it plays.

The toast shows "Achievement unlocked" and the title at the top centre for three seconds, one at a time, drawn over the game like the debug overlay. It is small and plain, so a game with a look of its own can set `const ACHIEVEMENT_TOASTS: bool = false` on its `Game` and draw a banner itself; achievements are kept either way. A host of its own can do the same with `linterna::runtime::progress::ProgressKeeper`: `after_tick(session.events())` after each step, then `take_unlocked()` for the toasts, and `progress()` for the record (`is_unlocked`, `progress`, `scores`).

## Leaderboards and friends

The engine can send what a player earns to Game Center (iPhone, iPad and the Mac App Store) and Google Play Games (Android), and show leaderboards and friends. It is **new and has not run with a signed-in player:** see [what was checked](#what-was-checked).

A game that already reports [achievements and high scores](#achievements-and-high-scores) keeps reporting them the same way. It says that they go to the player's platform too, and keeps a `Social` in its state for signing in, screens and lists:

```rust
use linterna::social::{List, Screen, Social};

impl Game for CoinRush {
    const SOCIAL: bool = true;

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.social.update(inputs);                                  // first, on every tick
        if state.social.covered() { return; }                         // the platform's screen is up: stand still
        if state.just_lost { ctx.submit_score(MOST_COINS, state.coins as i32); } // once, on the tick the run ends
        if pressed_scores { state.social.show(ctx, Screen::Board(MOST_COINS)); }
        if pressed_friends { state.social.load(ctx, List::Friends(MOST_COINS)); }
        if pressed_sign_in { state.social.sign_in(ctx); }
    }
}
```

Then give the game a platform:

```rust
linterna::play::<CoinRush>(config).social(linterna::social::on_device::<CoinRush>()).run()
```

That is Game Center in an Apple app built with it, and Play Games in an Android app built with it. Elsewhere on a desktop a debug build gets a pretend platform with made-up players, which sends nothing. Anything else says that the platform is unavailable, and `state.social.available()` is false, so hide the buttons.

- **The device's own record comes first.** It is kept as before with no platform, offline and signed out. What was earned then waits in a file of its own and is sent when the player signs in or is online again. A second player on the device gets none of the first one's progress.
- **The first sign-in sends what the record already holds**, so an update that adds Game Center does not lose what players earned.
- **Report a finished score once**, on the tick the run ends. Every finished score is sent, not only a new best, because weekly boards need them.
- **Sign in, show and load only on a press.** The platform asks by itself at launch. Loading friends can open its permission dialog. The answer comes in `state.social.result()`: `InSettings` means the player can only sign in from the device's settings now, and `Denied` means the player or a parent does not allow it.
- **Names are for the screen only.** After a load, `rows()` says how many rows there are, at most 25, and `linterna::social::row_name(row)`, `row_rank`, `row_score` and `player_name()` go in a widget as text. A tick cannot read them, and no save or replay holds them.
- **Replays and online matches ask for nothing** and send nothing.

### Add it to the app

```toml
[package.metadata.linterna]
services = ["social"]                              # with "store" too, if the game sells something

[package.metadata.linterna.game_center]            # optional
friends = "Shows how your friends did."            # without it, friend lists are unavailable on Apple devices
achievements = { first-coin = "com.example.coinrush.first_coin" }
leaderboards = { coins = "com.example.coinrush.coins" }

[package.metadata.linterna.play_games]             # needed for Play Games: without it Android has none
app_id = "123456789012"
achievements = { first-coin = "CgkI_from_the_console" }
leaderboards = { coins = "CgkI_from_the_console" }
```

An achievement or table that `game_center` does not name has the same id at Apple as in the game. Google makes its own ids, so one that `play_games` does not name is not sent.

`cargo xtask social <game>` prints what to make in App Store Connect and in Play Console, says which of Google's ids are missing, and refuses an id the game does not have. It creates nothing in any account. Then write the projects again with `cargo xtask ios <game> --xcode` and `cargo xtask android <game> --gradle`. A game that asks for neither service gets the same project as before, with no new library, entitlement or permission. [Set up the stores](site/platforms/store-setup.md) has the whole list for each console.

Both consoles format a score. For a time, submit milliseconds and choose a format there. A board must keep the **best** score, since a waiting score can be sent twice.

### In a test

`linterna::social::TestSocial` signs players in and out, goes offline and shows what was sent. `linterna::social::conformance::check` runs the checks every platform must pass, and a platform of your own is a `linterna::social::SocialBackend`.

### What was checked

- The rules (what waits, for whom, and what is sent again) have tests against the pretend platform.
- Game Center: the generated framework was built by Xcode 27.1 for the simulator, and the messages between the engine and Apple's framework ran on a Mac with nobody signed in. Nobody has signed in, sent a score or opened Apple's screens, on a simulator or a device.
- Play Games: a debug and a shrunk release Android app were built with it, but **its Kotlin was changed a little afterwards and that version has not been compiled**. It has not run on a device or an emulator, and nothing was sent to Google. Google's library adds no permission to the app.
- Android has no friends screen: `Screen::Friends` answers `Unavailable` there, and `List::FriendList` works on both.
- Times are all-time only: daily and weekly lists are queued, and so are Game Center challenges.

## Daily runs, saved profiles and fresh sessions

A game can start each session from what the device knows at launch: today's local date (for a daily run), the features the device has, which entry point the player chose, and the game's own saved profile (records, unlocks, settings). Set `LAUNCH_CONTEXT` and the window, the iPhone and iPad app and the web player hand the game a `LaunchContext` when a session starts. The context is stored in the replay, so a replay, `verify`, a clip or a bug report runs exactly as the session did. `tick` never reads the clock or the device: anything that changes during a session arrives as input.

```rust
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

The profile is a JSON document the engine keeps but never reads. `ctx.save_profile()` marks the tick; after it the host calls `profile(state)` and writes the whole document (atomically, at most 1 MiB) before the next tick. `read_profile(saved)` runs on the document as loaded and is where a game checks it and migrates older formats: every format the game ever shipped must read, and anything else should be refused there. A saved profile that is not JSON, or that `read_profile` rejects, is moved aside, never overwritten, and the session starts with none. If `init_launched` still fails on a profile, the host starts the session without it and moves the saved copy aside too (and saves nothing if it cannot), so a bad save never stops the game from starting or gets overwritten. Never fall back to a default profile inside `init_launched`: the first save would replace the player's records. A `null` profile means none.

`ctx.end_session(entry)` ends the session after this tick: the host saves first, then starts a new session with that entry, today's date, the latest profile and a new seed. The game must make sense when a host keeps playing the same session instead (the agent tools and headless runs do). The host also starts a new session with entry 0 by itself when the date changes or after a background of at least `BACKGROUND_RESTART_SECS` (30 minutes by default, counting device sleep), but only while `restartable(state)` is true, so a run in progress is never cut short: it restarts at the first restartable moment after the run ends.

A link can start the first session at an entry point. Name the entries a host may start at in `LAUNCH_ENTRIES` (entry 0 needs no name):

```rust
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

Each new session gets a fresh seed from the device, unless `linterna::play(config).seed(n)` sets one (then every session gets `n`); `linterna play` keeps its `--seed`. Capabilities are `Capabilities::none()` (no motion, no haptic patterns, microphone `Absent`) at this version, on a phone too: a game with `Game::MOTION` looks at `Inputs::motion` instead; `linterna::play(config).capabilities(caps)` tells the game a set for trying its paths on a development machine. The web always reports none.

The profile lives where the achievements do: the `linterna-profile-<name>` slot in the saves folder (`progress_saves` moves it, `None` keeps nothing), beside the config for `linterna play`, and `localStorage` under `linterna.profile.<name>` on the web. Set-aside copies are kept, never replaced: in `localStorage` they accumulate under `linterna.profile.<name>.unreadable`, `.unreadable-2` and so on until the page's storage is cleared, and on desktop and iOS beside the save, up to 1,000. Replays, headless runs and the agent tools never write it. A game under `Shell` does not get a launch context. A replay of a launched session is version 2 and carries the context in its `launch` field; replays of other games stay version 1, byte for byte as before.

## Saves

A game saves its progress by keeping its state in a slot and loads it back into a session that plays on exactly as the original run would have: the same hash after every following tick, given the same inputs. Saves are separate from replays and from `Shell`'s replay-based `SaveSlot`. A save holds one state, not a history, so it stays small however long the game has been played.

A game opts in with `SaveGame`. Its state must also be `Deserialize`, and must read back exactly as it was written (a `#[serde(skip)]` field the hash covers is refused when saving):

```rust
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

`linterna::play(config).saves().run()` turns saving on in the window, on the desktop and on iOS. In the browser, register the game with `web::GameEntry::with_saves::<MyGame>(name, config)` instead of `GameEntry::new`: the same requests and keys keep the slots in the page's `localStorage`, one entry per slot named `linterna.save.<game>.<slot>` (`web::saves::WebSaves`), with the same toasts and the same refusals; browsers allow about 5 MiB a site, and Safari clears it after seven days without a visit. F5 saves to the slot `quick` and F8 loads it (set `QUICK_SAVE_KEYS` to `false` to keep saving to the game's own menus; a game that binds F5 or F8 itself keeps them). From `tick`, `ctx.save_to(0)` saves to the first of `SLOTS` as the state is after that tick, `ctx.load_from(0)` replaces the game with that save after the tick, and `ctx.delete_save(0)` empties that slot (silently, unless it fails). Like achievements these are output, never state: headless runs, replays and the agent tools ignore them. A toast says "Saved", "Loaded" or why not ("No save in quick", "Made by a newer version of the game"). Saves are written off the frame thread, so a save never stalls a frame.

The saves sit in `saves/slots` inside the game's data folder (`linterna::data_dir`), one `<slot>.json` each. A save replaces its file all at once (a temporary file, flushed, renamed over the old one, then the folder flushed), so a crash or a full disk mid-save leaves the previous save. Slot names are 1 to 40 lowercase letters, digits, `_` and `-`; names starting with `linterna-` are the engine's.

Outside the window, `linterna::saves::Saves` keeps one game's slots in any `SaveStore`: `saves.save("slot-1", &session, now_ms)`, `saves.load("slot-1", snapshot_every)` (a `Session` at the saved tick), `saves.info`, `saves.list()` (every slot with its details, or why it cannot be read; a damaged save is listed, never hidden) and `saves.delete`. `linterna::saves::on_device::<G>()` is the window's folder; `MemoryStore` keeps them in memory for tests. A loaded session holds the ticks from its save on, so it cannot seek earlier or record a replay from tick 0 (`try_record` says so, and an F9 bug report of it has the state and the screenshot but no replay).

When the state changes shape, old saves keep loading:

- A new field with `#[serde(default)]` loads from older saves with its default. Nothing else is needed.
- For anything else (a renamed or removed field, a new meaning), raise `STATE_VERSION` and teach `migrate` the step from the previous version. It runs once per version until the save is current, on the saved state and config as JSON:

```rust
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

A save the game cannot read is refused with a clear `SaveError`, never guessed at: `NewerState` (made by a newer version of the game), `NewerFormat` (a newer Linterna), `Migration` (no step from that version), `WrongGame`, `Corrupt` (the checksum at the end of every save does not match, or the state does not parse), `NotASave`, `Refused` (it cannot be loaded here) and `Content` (its content packs are not the ones at hand). `STATE_VERSION` covers the saved config's shape too.

A test that every game with saves should have: save at some tick, load, and check the hashes match the uninterrupted run.

```rust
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

### Saves in a game with launch contexts

A save of a game with `LAUNCH_CONTEXT` keeps the session's launch context (its date, capabilities and entry point; not the profile), and the window loads it like any other save. The save's state holds the game's own copy of its profile as it was when saved, while the player's records since then are in the host's profile, so the game says what a load does with it in `Game::adopt_profile`:

```rust
fn adopt_profile(state: &mut State, host: HostProfile<'_>) -> Result<(), String> {
    match host {
        HostProfile::Latest(profile) => state.records = Records::from_profile(profile),
        HostProfile::Empty => state.records = Records::default(),
        HostProfile::Unknown => {} // the host could not read its profile; keep the save's, nothing is written
    }
    Ok(())
}
```

By default every load is refused (the toast says why), since the engine cannot tell whether a state holds a profile; a launch game with no profile copy returns `Ok(())`. Saves made before saves kept the context (format version 1) are refused in a launch game with a reason, and still load in any other. A loaded save from an earlier day plays on while its run lasts and restarts into today at the first restartable moment, like a session left open overnight; one saved at rest shows "Loaded" and restarts about a second later, which is intended. Quick-save keys are on by default (`SaveGame::QUICK_SAVE_KEYS`), so a daily-run game that must not be replayed from a save sets it to `false` and keeps its `SLOTS` away from the daily.

Every new save is format version 2, or 3 when it was made with content packs. A device still on Linterna 0.7 reports these saves as made by a newer Linterna, and cloud sync of those slots waits until it updates; nothing is lost.

#### Suspend and continue

A launch game can ask whether a slot holds a save, for a title screen that offers "Continue" only when there is a run to continue. Each session's `LaunchContext::saves` lists the game's filled slots when the session started, by index in `SLOTS`, with the saved tick, `saved_at_ms` and `label`; `launch.saved(i)` finds one. Saves that would be refused on load (damaged, another game's, a newer state version) are not listed. The window and the web player fill it for a game with saves (`.saves()`, `GameEntry::with_saves`); everywhere else, and in a session loaded from a save, it is empty. Like the rest of the context it is in the replay, so a replay starts with the same title screen.

```rust
const RUN: u32 = 0; // SLOTS = &["run"]

fn init_launched(config: &Config, seed: u32, launch: &LaunchContext) -> Result<State, ConfigError> {
    let profile = /* launch.profile_as(), as above */;
    Ok(State::new(config, seed, profile, launch.saved(RUN).is_some()))
}

fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
    if state.picked_continue {
        ctx.load_from(RUN);
    } else if state.leaving {
        state.leaving = false; // the tick after the save goes to the title, so the save holds the run
        state.screen = Screen::Title;
        state.can_continue = true; // the list is as of the session's start, so note your own saves
    } else if state.picked_save_and_quit {
        ctx.save_to(RUN); // saves the state as it is after this tick
        state.leaving = true;
    } else if state.continued || state.run_just_ended {
        state.continued = false;
        ctx.delete_save(RUN); // a run is continued once, and a finished run never
        state.can_continue = false;
    }
}

fn adopt_profile(state: &mut State, host: HostProfile<'_>) -> Result<(), String> {
    // ... take the host's profile, as above; this runs on every loaded save before its first tick
    state.leaving = false;
    state.continued = true;
    Ok(())
}
```

The list never changes during a session: it is read again when the next one starts (after `end_session`, a date change or a long background). Meanwhile the game keeps its own note of what it saved and deleted, as above.

Loading a suspended run never rolls back what the player bought or unlocked since: keep that in the profile, call `ctx.save_profile()` when it changes, and take the host's copy in `adopt_profile` (above). A load replaces the run's state, then `adopt_profile` puts the latest profile back into it before the first tick.

### Cloud saves

The same slots can follow a player between devices, through any provider. The `cloud` feature of `linterna` (on by default) lets you hand `Play` a backend:

```rust
use linterna::saves::cloud::FolderBackend;

linterna::play::<CoinRush>(config)
    .saves()
    .cloud(FolderBackend::new("/Volumes/Shared/coin-rush-saves"))
    .run()
```

The engine owns the rules; a backend only stores bytes. `linterna::saves::cloud::CloudBackend` is a small trait (list, download, a conditional upload, and removing old tombstones), so a provider is an adapter: `MemoryBackend` for tests, `FolderBackend` for a folder on this machine or a network share (`FolderBackend::synced` for a folder that Dropbox or Syncthing copies), and adapters as their own crates. `cloud_http::HttpBackend` (the `cloud-http` feature, `linterna::saves::cloud_http`) works with any server that speaks the protocol in `docs/cloud-protocol.md`; iCloud, Firebase and Steam adapters are still to come. `cloud::conformance::check` runs the checks every backend must pass.

With HTTP, a device signs in once and the game keeps the credentials in a reserved slot of its own save store (they never sync): `HttpBackend::register(url, &mut store)` on the first device, `backend.link_code()` to show a short code there, and `HttpBackend::join(url, code, &mut store)` on another device. After that, `HttpBackend::signed_in(&store)` picks the device up again without a request, so a game started offline still plays and syncs later; `backend.sign_out(&mut store)` forgets it and revokes its token. The engine has no sign-in screen of its own, so the game shows the code and asks for it. Each game keeps its own sign-in, so a player links each game separately. The token only travels over HTTPS (or to this machine, for local testing), and the backend connects directly, ignoring proxy environment variables.

The window syncs on a thread of its own when the game starts, then after saves at most every 30 seconds, and waits longer while the cloud is unavailable; offline play is never held up. Sync decides slot by slot by each save's content: a save changed on one device goes to the other; a deleted save travels as a tombstone (a slot simply missing from the cloud is never taken as a delete), and applying a remote tombstone keeps the local save as a conflict copy before removing the slot; a change beats a delete; and when two devices both changed a slot, the later save wins on both and the other is kept as a conflict copy on the device where the two met. A toast says so. Every save that moves is checked first, so a damaged cloud copy never replaces a good save, and a damaged local save is never uploaded. On a backend without conditional writes (such as a synced folder), every save that sync replaces is kept as a copy. At most three conflict copies are kept per slot: the one just made, which stays however old its save is, and the newest others.

Conflict copies never sync and never show in `list`. `saves.conflicts()` lists them with their slot and details, `saves.restore_conflict(name)` puts one back in its slot (the next sync sends it out), and `saves.delete_conflict(name)` drops it. A game can also sync itself, from any thread, with `cloud::sync(G::NAME, &shared_store, &mut backend, now_ms)`, which returns what moved; `cloud::try_sync` returns `SyncBusy` instead of waiting while another sync runs. Switching to another account (a backend with another `id()`) starts afresh: saves that differ on the two sides are kept as conflict copies.

## Selling things

A game lists what it sells, keeps a `Purchases` in its state, and hands `Play` a store. The engine does the rest: it asks the store, delivers each purchase once even when the game stops halfway, remembers what is owned while offline, and takes back what was refunded. `crates/samples/src/garden.rs` is a whole game with a shop (`cargo run -p samples --bin garden`).

```rust
use linterna::store::{Period, Product, Purchases};

pub static PRODUCTS: [Product; 3] = [
    Product::unlock("night_garden", "Night garden", "Watch your flowers under the stars.").test_price("$2.99"),
    Product::consumable("plant_food", "Plant food", "Grows ten petals at once.").test_price("$0.99"),
    Product::subscription("garden_club", "club", Period::Month, "Garden club", "Every watering counts twice.").test_price("$1.99"),
];
```

An unlock is owned for good, a consumable is counted and spent, and a subscription is active until it ends. The first name is the product's id at the store. Saves and replays hold a product's place in the list, so only add at the end, and call `.retired()` on one you stop selling instead of removing it.

In the game:

```rust
fn products() -> &'static [Product] { &PRODUCTS }

fn tick(state: &mut MyState, inputs: &Inputs, ctx: &mut TickCtx) {
    state.store.update(inputs);                      // first, on every tick
    if state.store.owns(NIGHT) { /* the night garden is theirs */ }
    if feeding && state.store.spend(ctx, FOOD, 1) { /* one plant food is gone: grow ten petals */ }
    if let Some(result) = state.store.result() { /* the last purchase ended: result.outcome says how */ }
}
```

`Purchases` belongs in the state and in its hash (`state.store.hash_into(h)`). A save may hold it too: after a start or a load the store says again what is owned, and `ready()` is false until it has. What a consumable gave goes in the profile (`Game::profile`), as the garden's petals do, because an older save would take it away and not give the consumable back.

A ready-made shop is one call inside a screen of your own, and one more for its buttons:

```rust
linterna::store::ui::panel::<MyGame>(n, &state.store);            // in ui()
linterna::store::ui::handle(&mut state.store, &event, ctx);      // in tick(); true when the event was the shop's
```

It shows each product with the store's title and price, what is owned, Restore purchases (which the App Store requires) and Manage subscription. `panel_with` takes `Words`, for a translated or reworded shop. A shop of your own calls `buy(ctx, product)`, `restore(ctx)` and `manage(ctx)`, and shows a price with `linterna::store::price::<MyGame>(product)` as a label. A price is only ever a label: it differs by country, so no tick can read one.

Then give the game a store:

```rust
linterna::play::<MyGame>(config).store(linterna::store::on_device::<MyGame>()).run()
```

In an iPhone, iPad or Mac app whose Xcode project has the `LinternaServices` framework, that is the App Store, and in an Android app whose project has `LinternaStore.kt` it is Google Play; see below. Elsewhere on a desktop a debug build gets the pretend store, which takes no money and asks how each purchase should end: bought, cancelled, declined, or waiting for a parent's approval. Manage subscription ends, refunds and approves. A release build without a store, and a phone or tablet app without its part, say that the shop is unavailable. Each store is a `linterna::store::StoreBackend`, and `linterna::store::conformance::check` runs the checks every one must pass.

A desktop game sold as a direct download can sell through a server of yours, which talks to whichever payment provider you pick and holds its keys. Add the engine's `store_http` crate and give the game its `HttpStore`. The player pays in their own browser, on a page the server names, and the game learns how it ended by asking the server, never from the browser. [The store protocol](store-protocol.md) says what such a server answers. The engine has the client only: there is no server to run yet, and it has not been tried with a real provider. It does not work in a browser build.

To sell through the App Store, say so in the game's manifest:

```toml
[package.metadata.linterna]
services = ["store"]
```

`cargo xtask ios <game> --xcode` then adds the framework, which holds the only Swift in the app, and `cargo xtask release` does the same for the Mac App Store (a direct download cannot use the App Store). `cargo xtask store <game>` writes `Products.storekit` from `Game::products` and lists what is left to enter in App Store Connect. Write the project again after that, and pressing Run in Xcode buys from the file: no App Store Connect set-up, no network and no money. Sandbox and TestFlight purchases need the products in App Store Connect. A project generated before a change to the framework must be written again.

To sell through Google Play, the same `services = ["store"]` is enough: `cargo xtask android <game>` adds Google's billing library, a Kotlin file and its hooks to the Android project, and the library adds the permissions for billing, internet and network state. A game that sells nothing gets none of them. `cargo xtask store <game>` also prints what to enter in Play Console. Three things differ from the App Store:

- A purchase can wait for a cash payment for days. Nothing is given until it is paid, and it is delivered at the next start if the game was closed.
- Changing to another subscription of the same group happens at once, and what is left of the old one becomes time on the new one. A subscription whose payment failed is not owned, and buying it again opens Google's page to put the payment right.
- A consumable that was used and refunded later keeps its units, since only a server can hear of that refund. Free trials and introductory offers are not shown (queued).

What the owner makes in each console, in order, is in [Set up the stores](site/platforms/store-setup.md).

In the browser, name the store in the game's entry: `web::GameEntry::new::<MyGame>(name, config).store(web::services::pretend::<MyGame>)`, and any other integration with `.services(|| vec![..])`. What the player bought is kept in the page's `localStorage`. Browser builds are always optimized, so the pretend store is in one only when you ask for it: `cargo xtask web garden --test-store` builds the sample's page in `dist/web/garden/`, with a banner that says nothing costs money. A game's own web crate turns on the feature `web/test-store` for that, and `cargo xtask release` and `cargo xtask bundle` refuse such a build. A release command of your own should call `devtools::web::refuse_pretend_store` too.

In a test, `TestStore::new().answering(Outcome::Purchased)` buys without asking; `refund`, `expire`, `offline` and `approve_pending` do the rest. `crates/samples/tests/garden.rs` plays a visit to the shop with it.

### Any other service

The store is one user of a general way in. A game asks with an event, `ctx.ask("ask.weather.today", id, value)`, and the answer comes back in `inputs.signal`, one a tick. Answers are part of the recorded inputs, so a replay hears the same ones and never talks to the service. On the other side is a `linterna::services::Service` (`handle` takes a request, `poll` gives the next answer), added with `linterna::play(..).service(MyService::new())`. `linterna::services::conformance::check` checks one.

## Online play

Two to four people can play one game over the internet with rollback netplay: each member simulates every tick from the same inputs, predicts the others' inputs until they arrive, and rolls back and re-simulates when a prediction was wrong. They find each other with a six-character code through a relay, which only forwards bytes; checksums catch any difference between members.

A game opts in with its `Netplay` declaration, and can change the config an online match uses (Pong makes both paddles human):

```rust
const NETPLAY: Netplay = Netplay::players(2, 2); // at least 2, at most 2 players

fn online_config(config: PongConfig) -> PongConfig {
    PongConfig { p1: Controller::Human, p2: Controller::Human, ..config }
}
```

Try it with Pong on one machine. Start a relay, then host in one terminal and join in another with the code the host's title shows:

```bash
linterna netplay-server
```

```bash
linterna online pong --relay ws://127.0.0.1:9300 --host
```

```bash
linterna online pong --relay ws://127.0.0.1:9300 --join K7M-Q2X
```

Either player's keys (W and S, or Up and Down) drive your own paddle. The title shows the code while the host waits, then the tick, round trip and input delay. Codes ignore case, spaces and dashes. `--name` sets the name the room shows; `netplay-server --bind 0.0.0.0 --port 9300` lets other machines on the network reach the relay (use the host machine's address in `--relay`). A desync writes `desync.json` with the first tick that differs.

In the browser, `cargo xtask web pong` builds the page into `dist/web/pong`; served from `localhost` it shows a Play online button that uses the local relay at `ws://127.0.0.1:9300`. Elsewhere, give the page a relay: `index.html?relay=wss://relay.example.com`. A page served over `https` can only use a `wss://` relay. Browser and desktop members can share a room. Keep the tab in front: a hidden tab stops drawing, which pauses the match for everyone.

Without a window, for scripts, tests and agents: `--headless --ticks 600 --script 1` plays scripted inputs (from `InputScript::new(1)`) and prints JSON lines, `{"code":"K7MQ2X"}` once the host waits and `{"hash":"...","tick":600}` when tick 600 is confirmed; `--record run.json` writes the match's replay, which `linterna game-verify run.json` re-runs. Two headless members with different `--script` seeds print the same hash.

**Relays.** Any server that speaks `docs/netplay-protocol.md` works, through one seam: `netplay::lobby::LobbyProvider`. The engine has three: `netplay::lobby::MemoryRelay` (in the process, for tests), the development server (`linterna netplay-server`, `netplay_native::DevServer`) and a Cloudflare adapter in `cloud/netplay-relay/` (a Worker and one Durable Object per room; its README says what deploying it takes). `netplay_native::UrlLobby` connects to any of them by URL (`ws://` or `wss://`), and the web build's `web::online::BrowserLobby` does the same in a browser. To check a relay, `cargo run -p netplay_native --example relay_check -- wss://relay.example.com` plays 240 ticks through it and prints whether both members agree.

In code, `netplay::online::OnlineMatch` is one member of a match behind one call a frame:

```rust
use netplay::online::{OnlineMatch, OnlineOptions};
use netplay::start::DelayPolicy;
use netplay_native::UrlLobby;

let opts = OnlineOptions { name: "Ada".into(), config, seed, delay: DelayPolicy::Auto, random };
let mut m = OnlineMatch::<Pong>::host(&mut UrlLobby::new("ws://127.0.0.1:9300"), opts)?;
loop {
    m.frame(now_ms, elapsed_ns, &mut |_state| my_slot_inputs(m.owned_mask()));
    if let Some(state) = m.state() { /* draw it */ }
}
```

`m.phase()` says where it is (connecting, waiting with the code, playing, ended and why), `m.status()` has the round trips and input delay, and `m.confirmed_hash(tick)` and `m.record()` give what a test compares.

**Who can be trusted.** Players do not authenticate each other, and the relay is trusted to forward bytes faithfully. Whoever runs the relay, or anyone on the network path of a plain `ws://` connection, can read every input and change or forge any player's inputs. Checksums catch members whose simulations differ, not inputs changed for everyone. So play over `wss://` and only through relays you trust (your own deployment, or the development server on your own network); treat `ws://` as for one machine or a trusted LAN. A join code is the only key to a room: anyone with it can join until the match starts. The reference server and the Cloudflare adapter limit abuse (8 live rooms per address, a 5-second handshake deadline and 16 connections per address on the development server, rate limits on the Cloudflare adapter), and every client drops messages over 16 KiB.

Limits for now: matches go through the relay only (no direct links), a player who leaves ends the match after 10 seconds (no drop-in or rejoin), and only Pong is wired into `linterna online` and the web page (another game needs one line in each: `crates/app/src/online.rs` and `crates/web/src/online/play.rs`). Online Pong plays each sound event once its tick is confirmed.

## Mods and content packs

A content pack changes a game without rebuilding it: tuning, levels, text, images and gameplay mods, loaded at runtime. A game with no packs plays exactly as before, from its embedded assets, with every hash unchanged. Packs and mods are deterministic: a replay or save records exactly which packs (and mod runtime) it ran with, by hash, and refuses to load without them rather than guessing. `crates/samples/packs/dodge-tougher` is a complete example for Dodge (`crates/samples/src/dodge.rs`).

### Packs

A pack is a folder with a `pack.json` at its root, or the same folder as one `.lpak` file:

```json
{
  "format": 1,
  "id": "dodge-tougher",
  "version": "1.0.0",
  "game": "dodge",
  "title": "Dodge, tougher",
  "mods": [{ "name": "flanker", "module": "mods/flanker.wasm", "api": 1 }]
}
```

Every other file is the pack's content at its logical path (lowercase, `/`-separated, such as `dodge/tuning.json`). `content::pack_schema()` describes every manifest field (`description`, `authors`, `license` and `requires` are optional). Load one with `Pack::from_folder(path, &Limits::DEFAULT)` (not on the web) or `Pack::from_lpak(bytes, &Limits::DEFAULT)`, and write one with `pack.to_lpak(true)`. From the command line, `linterna pack build <dir> --out <file.lpak>` (with `--no-compress` to store files uncompressed) validates a pack folder and writes a `.lpak`, and `linterna pack inspect <path>` prints a pack folder or `.lpak` file's manifest summary, hash, size and sorted logical paths as JSON. Loading is strict and bounded by `Limits` (bytes per file, pack and set, files per pack, packs and mods per set, module size), checked before anything is allocated or inflated; a host may lower the limits with `Limits::new`, never raise them. The defaults suit a desktop: compressed files mean a small `.lpak` download can still inflate to the 512 MiB `pack_bytes` limit (and a set to 2 GiB), so on the web and on phones pass lower limits, for example `Limits::new(Limits { pack_bytes: 64 << 20, file_bytes: 16 << 20, set_bytes: 128 << 20, ..Limits::DEFAULT })`. Links are never followed, a path can never leave the pack, and every problem is an error naming the pack and file, never a panic. A folder is trusted not to change while it loads: someone who can write it at the same moment could swap a checked subfolder for a link before it is read (and on Windows a checked file for another), so load folders only the player or the game controls, and take packs from anywhere else as `.lpak` files, which are read from memory. A pack's identity is its id, version and SHA-256 hash (`pack.hash()`), computed over its manifest and files in a fixed order, so the same pack hashes the same everywhere.

### Content in a game

`ContentSet::new(game, packs, &limits)` stacks packs in order: a later pack's file replaces an earlier one's at the same path. Start a session with one: `Session::<G>::with_content(config, seed, None, set, snapshot_every)`. The game sees it in two places:

```rust
fn init_content(config: &DodgeConfig, seed: u32, _: Option<&LaunchContext>, content: &ContentSet)
    -> Result<DodgeState, ConfigError> {
    let mut config = config.clone();
    if let Some(t) = content.json::<Tuning>("dodge/tuning.json").map_err(|e| bad(e.to_string()))? {
        config.spawn_every = t.spawn_every.unwrap_or(config.spawn_every);
    }
    Dodge::init(&config, seed)
}

fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
    let speed = ctx.content().json::<i32>("rules/speed.json").ok().flatten().unwrap_or(4);
    // ...
}
```

`init_content` defaults to `init`, so a game that ignores content needs no change. `content.file(path)`, `text(path)`, `json(path)` and `list(prefix)` read the stacked files; `content.cached(|set| ...)` computes something once per set (a parsed level list, say) and shares it between clones. Treat pack data as untrusted input and validate it as you would a config.

Content is part of a session's identity. `record()` writes a version 3 replay with the set's manifest; `SaveFile::of` and `Shell::save` record it too. Loading one that names packs needs a `ContentLibrary` holding them: `verify_in::<G>(&replay, &library)`, `Session::from_replay_in`, `SaveFile::into_session_in`, `Saves::load_in`, `Shell::load_session_in`, and `query::first_tick_in`, `spans_in`, `count_in`, `repro::reproduce_in` and `session_at_in` for replay queries. Without the right packs they refuse with a `Mismatch` that says which (missing, changed hash, extra, wrong order, other mod runtime). The library-less forms refuse a replay or save with content, and moment links refuse content for now.

### Mods

A mod is a WebAssembly module in a pack, run by `wasmi`, a pure-Rust interpreter, so it runs the same on every platform, the web and iOS included. Mods are integer-only (floats are refused when the pack loads), have no clock, files, network or host randomness, and spend fuel: per call, per mod per tick and for all mods per tick. A mod that misbehaves (traps, runs out of fuel, breaks a limit) is faulted and never called again in that session, with a `mod_fault` event; the game and its other mods tick on. A mod runs only when the fuel all mods share in a tick can still pay for a whole call; once it cannot, that mod and the later ones are skipped for that tick with a `mod_skipped` event (its id is the mod's slot); a game that sees one mod skipped tick after tick can raise `fuel_per_tick_total` (at least `fuel_per_call` times the number of mods lets every mod run every tick) or tell the player. The budgets must nest (`fuel_per_call <= fuel_per_tick <= fuel_per_tick_total`), so a mod that never stops always faults on its own call budget.

The game decides what mods may see and do. Turn on the facade's `mods` feature, then declare a `ModApi` once and keep a `ModHost` in a state field named `mods`:

```rust
use linterna::mods::{ModApi, ModHost, ModView};

pub static DODGE_MODS: LazyLock<ModApi> = LazyLock::new(|| {
    ModApi::new(1)
        .hook("on_tick", &[], false, "Every tick while the player is alive.")
        .fact("survived", "Ticks survived so far.")
        .command("spawn", &["side", "along"], "One more chaser on an edge.")
});

#[derive(Clone, Serialize)]
pub struct DodgeState {
    // ...
    #[serde(skip_serializing_if = "ModHost::is_empty")]
    pub mods: ModHost, // ModHost::new(&DODGE_MODS, content) in init_content; ModHost::none() in init
}

// In tick: fill a view from the state, call the hook, apply the commands with the game's own checks.
let mut view = ModView::new(&DODGE_MODS);
view.set_fact(0, i64::from(state.survived));
for command in state.mods.call(&DODGE_MODS, ctx, "on_tick", &[], &view).commands {
    Dodge::spawn_at(state, command.args[0], command.args[1]); // clamps and caps, as for any input
}
```

Mods never touch the state: they read the view's facts and tables, keep integers in their own store (`get` and `set`), draw random numbers from their own streams (`rand`, in streams from `0x8000_0000` up, so keep the game's own streams below that), emit events and log lines (shown, never hashed or replayed; `Session::mod_logs`), and issue commands that the game applies or ignores. Hash the host with the rest of the state (`HashState::hash(&state.mods, h)`); a host with no mods writes nothing, so adding the field changes no hash. `DODGE_MODS.schema()` lists every hook, fact, table, column and command with the exact WebAssembly import or export it is, the `linterna` functions, the limits and the runtime, for mod authors and agents. `mods::check_all(&api, &set)` says what a host will do with each mod of a set before running it.

A mod can be written in any language that compiles to WebAssembly without floats. The example is hand-written WAT:

```wat
(module
  (import "fact" "survived" (func $survived (result i64)))
  (import "command" "spawn" (func $spawn (param i64 i64)))
  (func (export "on_tick")
    (if (i64.eq (i64.rem_u (call $survived) (i64.const 120)) (i64.const 60))
      (then (call $spawn (i64.const 2) (i64.const 0))))))
```

Compile it with any WAT compiler (`wat::parse_str` in Rust) and list the `.wasm` in `pack.json`. Facts, tables and commands are imported by name, so a game may add or reorder them without breaking mods; removing or changing one raises the API's `oldest`.

## Tile maps from a sprite sheet

`world::draw_tiles` draws a map as coloured squares. To draw it from a sprite sheet, give `world::draw_tile_sprites` the map, the rectangle to draw, a `TileSheet` (the sprite, its layer and the reserved `TileDrawIds`), how each tile is drawn and which neighbours join it:

```rust
use linterna::world::{TileArt, TileSheet, draw_tile_sprites};
let art = |t: Tile| match t.id { 1 => Some(TileArt::Edge(0)), 2 => Some(TileArt::Frame(16)), _ => None };
draw_tile_sprites(&map, min, max, &sheet, art, |a, b| a.id == b.id, out)?;
```

`TileArt::Frame(n)` always draws frame `n`; `TileArt::Edge(first)` picks one of sixteen frames from the four neighbours (add 1 for the one above, 2 right, 4 below, 8 left, as seen on screen); `TileArt::Blob(first)` picks one of the 47 blob frames from all eight. `draw_cell_sprites` does the same for any grid of your own, and `tile_frame` gives one cell's frame.

## Isometric and hex maps

Both keep their cells in an ordinary `TileMap`, so saving, hashing and diffs work as for square maps. All the math is integer; nothing here uses floats.

An isometric map is the square grid drawn as 2:1 diamonds. Simulate it exactly like a square map, in tile units (`find_path`, `visible_tiles`, `distance_field` and `move_box` all apply), and use an `IsoGrid` to draw it and to pick tiles. `find_path` steps diagonally too; for four-way movement, as many iso and tactics games use, call `find_path_with(&map, from, to, limits, PathMoves::Four)`. Tile `(0, 0)` is at the top, `x` runs down to the right and `y` down to the left, as in Tiled. Draw the floor on a low layer, then give walls, units and props to `push_iso_sorted`, which orders them back to front even for long walls and things standing on blocks:

```rust
use linterna::world::{IsoArt, IsoBox, IsoDraw, IsoGrid, draw_iso_tiles, iso_tile_sprite, push_iso_sorted};
let grid = IsoGrid::new(Fx::from_int(32), Fx::from_int(16));   // diamond size in draw units
draw_iso_tiles(&map, grid, min, max, &floor_sheet, |_| Some(IsoArt::flat(0)), out)?;
let wall_art = IsoArt { frame: 1, rise: Fx::from_int(16) };   // art 16 units taller than its diamond
let mut things = vec![IsoDraw {
    space: IsoBox::tile(wall, Fx::ZERO, Fx::ONE),             // footprint and height in levels
    id: wall_id, snap: true,
    item: iso_tile_sprite(grid, wall, wall_art, sprite, 1),
}];
things.push(IsoDraw {
    space: IsoBox::point(unit_feet, Fx::ZERO, Fx::ONE),        // a unit is a point at its feet
    id: unit_id, snap: false,
    item: unit_sprite_at(grid.standing_center(unit_feet, Fx::ZERO, half_height)),
});
push_iso_sorted(grid, things, out);
let under_pointer = grid.tile_at(cursor);   // cursor is a draw-space WorldPos; tile_at_level for raised floors
```

A hex map names cells by axial `Hex { q, r }` and stores them at the column and row a `HexGrid` gives (`to_offset`, `from_offset`), pointy or flat topped, odd or even offset. The square queries do not apply to hex maps; use the hex ones:

```rust
use linterna::world::{Hex, HexGrid, HexOffset, HexOrientation, draw_hex_tiles, find_hex_path, hex_move_range, hex_visible};
let grid = HexGrid::new(HexOrientation::PointyTop, HexOffset::Odd, Fx::from_int(28), Fx::from_int(32));
let at = grid.from_offset(stored);
let step_cost = |t: Tile| (!t.solid).then_some(if t.id == SWAMP { 3 } else { 1 });
let range = hex_move_range(&map, grid, at, 4, step_cost);      // cells, costs, and path_to(cell)
let path = find_hex_path(&map, grid, at, goal, limits, step_cost)?;
let seen = hex_visible(&map, grid, at, 6, &|t| t.opaque);       // sorted; symmetric line of sight
let clicked = grid.hex_at(cursor);                              // exact, for any side length
draw_hex_tiles(&map, grid, min, max, &sheet, art, out)?;        // HexArt can rise above its cell
```

`Hex` also has `neighbors`, `distance`, `ring`, `within` and `line_to`, and `HexGrid` has `center` and `corners`. `TiledMap` reads isometric, staggered isometric and hexagonal maps: check `map.orientation`, then build the grid with `map.iso_grid()`, `map.staggered_iso_grid()` (drawn with `draw_staggered_iso_tiles`) or `map.hex_grid()` (in Tiled pixels, side length included).

A staggered map stores its tiles by staggered column and row, so tiles that touch on screen are often not neighbours in the map, and the square-grid queries (`find_path`, `line_of_sight` and the rest) give wrong answers on it. `grid.neighbors(at)` gives the four tiles that share an edge. To use the square-grid queries, copy each tile to `grid.to_iso(at)` in a second `TileMap`: with `grid.iso()` that is an ordinary isometric map that draws in the same place, and `grid.from_iso` leads back.

Objects of a staggered map keep Tiled's pixel positions, measured down from the top left corner of the map, while the grid has the top corner of tile (0, 0) at the origin. Import with `TiledUnits::World` and convert a point `(x, y)` to draw space, where `half_w` and `half_h` are half the tile size:

| Stagger axis and index | Draw position |
|---|---|
| Y odd, X odd | `(x - half_w, -y)` |
| Y even | `(x - 2 * half_w, -y)` |
| X even | `(x - half_w, half_h - y)` |

`grid.tile_at` then gives the tile under the object.

## Procedural levels from room templates

`world::rooms` builds a level from rooms you draw by hand: you make room templates in Tiled, write a recipe that says which rooms a level needs, and `generate` stitches a level from a seed. The same seed, recipe and templates always give the same level, on every platform, so a seed is enough to share a level or reproduce a bug. The rules are in `docs/superpowers/specs/2026-12-20-room-generator-contract.md`; the fixtures in `crates/world/tests/data/rooms` are a small working set to copy from.

A template is an orthogonal Tiled map saved as `.tmj` (or `.tmj.json`):

- Map properties: `tags` (comma-separated, required, such as `crypt,combat`), `weight` (how often it is picked, default 1) and `seal_tile` (the tile written over a door no room uses, default 1).
- The tile layer named `solid` (or any tile layer with the bool property `solid`) is collision; every other tile layer is art, copied into the level's art layer of the same name (or the string property `into`). The template's edge must be solid everywhere except at doors, so rooms only meet through doors. Collision tiles whose ids are listed in the map property `one_way_tiles` (such as `"2"`, or `"2,5"`; or the same property on the tileset) are one-way ledges: the player jumps up and walks through them, stands on them and can drop through. They land in `level.tiles` with `solid` and `opaque` clear and their id kept, so treat a non-solid, non-empty tile there as a one-way platform in the game's collision.
- Doors are rectangle objects of class `door`, one tile thick, on an edge. Two rooms connect where doors on facing sides have the same width and the same optional `kind` string. Give a corner door the string property `side`.
- Objects of class `spawn` and `loot` (each with an optional `table`) and anything else (a marker) are copied into the level with their properties. A spawn with `kind` set to `player` is the start; `waypoint` markers name the cells the player must be able to reach, and the exit room's first waypoint is the exit. Tile objects are not supported.
- Variants: tile and object layers with the string property `variant` (a group name) and optionally `option` and `variant_weight`; each placed room keeps one option per group.

A recipe is JSON:

```json
{
  "version": 1,
  "name": "crypt",
  "require_tags": ["crypt"],
  "movement": {"mode": "platformer", "jump_height": 3, "jump_distance": 4, "dash": 0, "wall_jump": false, "height": 2},
  "main": [{"tag": "entrance"}, {"tag": "combat", "count": [3, 5]}, {"tag": "exit"}],
  "corridors": {"tag": "corridor", "chance": [1, 3], "max_run": 1},
  "branches": [{"tag": "shop", "count": [1, 1], "from": ["combat"], "depth": [1, 2], "filler": "corridor"}],
  "bounds": [512, 256],
  "max_attempts": 64,
  "tables": {"crypt_enemies": [{"value": "skeleton", "weight": 3}, {"value": "", "weight": 1}]},
  "decor": [{"pass": "scatter", "layer": "decor", "tiles": [40, 41], "chance": [1, 6], "on": "floor"},
            {"pass": "autotile", "layer": "terrain", "mask": "blob", "first": 16}]
}
```

The main path runs from its first step to its last (each a single room), with optional corridors on its edges; a recipe with a single main step, such as `"main": [{"tag": "boss"}]`, makes a one-room level (a boss arena) whose room is both the entrance and the exit, so give that template a `player` spawn for the start and a `waypoint` at its way out for the exit, and the check still proves the way from one to the other; branches hang off rooms with the listed tags; `require` can demand a count of a tag. Rooms connect as a tree (no loops), are never rotated or mirrored, and are placed door to door with no overlap within `bounds`. `movement` says how the player moves, so the generator can check that every required room can be reached and left again (`two_way`, on by default): `platformer` (jump height and gap distance in tiles, an optional dash and wall jump, the player's height), `top_down`, or `none` to skip the check. The check is a box model of a jump, so give it the distance a jump really clears at its top; one-way ledges are understood; if a game moves in ways it cannot describe (ladders, swimming), use `none` and check with the game's own bot.

```rust
use linterna::world::rooms::{GenError, Recipe, TemplateSet, generate, generate_with};
let templates = TemplateSet::load_dir(Path::new("assets/rooms"))?;   // or TemplateSet::from_tiled_json on the web
let recipe = Recipe::from_json(&std::fs::read_to_string("assets/crypt.recipe.json")?)?;
let level = generate(&templates, &recipe, seed)?;
// level.tiles is the collision TileMap, level.layers the art TileMaps by name,
// level.rooms the placed rooms (a graph for a minimap), level.objects the spawns, loot and markers
// (with `pick` from their table), and level.start and level.exit cells.
let level = generate_with(&templates, &recipe, seed, &mut |level, rng| {
    // place what the recipe cannot say, with this level's own random stream
})?;
```

A seed that fails tries again with the next sub-seed, up to `max_attempts`; when all fail, `GenError::NoLayout` says how many failed at each stage and why the last one did, and `GenError::Invalid` reports a recipe that cannot work with the templates before any attempt. `level.digest()` hashes the whole level and `level.summary()` describes it as JSON.

From the command line, headless:

```
linterna rooms generate --templates assets/rooms --recipe assets/crypt.recipe.json --seed 7 --png level.png
linterna rooms sweep --templates assets/rooms --recipe assets/crypt.recipe.json --seeds 0..1000
linterna rooms bench --templates assets/rooms --recipe assets/crypt.recipe.json
```

`generate` prints the summary and draws the preview (solid dark grey, open cells light, one-way ledges tan, doors green or brown when sealed, spawns orange, loot yellow, markers purple, the start blue and the exit red); `sweep` reports the seeds that fail and the spread of rooms, dead ends and path lengths, which is how to tune a recipe; `bench` times generation per seed.

## A title screen

`game::Shell<G>` wraps a game in a title screen, pause, settings and an end screen. By default the title is the game's name; implement `Game::draw_title` to draw your own logo, art or world behind the Play and Settings buttons (they sit in the middle of the screen from y 280 down, and use draw ids below 100). `game::shell::draw_heading` writes a heading the way the shell does.

## Sound

Emit an event from `tick` with `ctx.emit("hit", id, value)`. Map events to sounds in an audio config and play with sound:

```rust
let sounds = linterna::Sounds::new(include_str!("../audio.json"))
    .file("hit", include_bytes!("../assets/hit.wav"));
linterna::play::<MyGame>(config).seed(1).sounds(sounds).run()
```

```json
{ "sounds": { "hit": "assets/hit.wav" },
  "events": { "hit": { "sound": "hit", "bus": "sfx", "volume": 0.8 } } }
```

`crates/pong/audio.json` shows volumes and panning, and `crates/teatime/audio.json` shows falloff and captions.

Music and stopping follow events too, so they stay in step with `tick` and with replays. `music_events` switch the looping music, crossfading over `fade` seconds; `stop_events` stop every playing copy of a `sound`, or fade out a whole `bus` (`music`, `sfx` or `master`; the music bus takes the music with it). An event can do both and still play its own sound, after the stop:

```json
{ "music": { "sound": "title" },
  "music_events": { "enter_caves": { "sound": "caves", "volume": 0.8, "fade": 1.5 } },
  "stop_events": { "game_over": { "bus": "music", "fade": 0.5 } } }
```

One event kind may appear in `events`, `music_events` and `stop_events` at once: the stop runs first, then the music switch, then the event's own sound. A `stop_events` entry names exactly one of `{"sound": "<name>", "fade": <seconds>}` (every playing copy of that one sound, the music too when it is that track, fades out, or stops at once without a `fade`, and nothing else on its bus is touched) or `{"bus": "<bus>", "fade": <seconds>}`. A bus fade fades what is playing at that moment; it does not lower the bus's volume, so a sound or a `music_events` track started afterwards plays at the usual level. To check the wiring in a test, make the player on a recording backend, `sounds.player(linterna::audio::NullBackend::recording())?`, hand it a tick's events with `handle_events(session.events(), 0.0, 10.0)` and read `backend().recorded()` (`crates/linterna/tests/sounds.rs` does this).

Sound captions help players who cannot hear: give an event's sound a `"caption": "footsteps"` and turn them on with `linterna::play(config).captions(true)` (off by default). When the sound plays and is in earshot, its caption shows at the bottom centre for three seconds, as `< footsteps` or `footsteps >` when it comes from that side, at most three at once, at the player's UI text scale. A caption is plain text, or a string table key with `caption_key`, which wins over `caption`. Headless, `linterna::audio::captions::Captions::new(&config)` with `hear` and `lines` gives the same lines. In the browser they are off until the page calls the exported `set_captions(true)` (for example from its own accessibility toggle); `set_captions(false)` hides them again.

A sound effect loops when its `events` entry says `"looping": true`, for ambience such as a crowd or a machine's hum. It plays until something stops it: an event in its own `stop_on` list (`"stop_on": ["victory", "music_title"]`), a `stop_events` entry naming its sound, or the event again, which starts the loop over instead of stacking a second copy.

`AudioPlayer` also has `crossfade_music`, `stop_sound` and `fade_bus` for tools that drive it directly.

Sounds can be WAV or Ogg Vorbis. Ship Ogg: it is several times smaller in the binary and the browser download. Keep the WAV sources in `audio/source/<name>.wav` in your crate and run `cargo xtask audio`, which encodes each to `audio/<name>.ogg` with a pure-Rust Vorbis encoder and records what each file was made from in `audio/encoded.json`; `cargo xtask audio --check` fails if any file is stale. Then point the config and `.file(..)` at the `.ogg` files.

Long sounds stream: an Ogg sound longer than 10 seconds keeps only its compressed bytes and is decoded a packet at a time as it plays, on the desktop and in the browser, so a long track never sits in memory decoded, and looping music starts over without a gap. Pick other sounds to stream, or change the length, with a `stream` section:

```json
"stream": { "sounds": ["theme"], "longer_than": 4 }
```

`AudioPlayer::is_streamed` says which sounds stream. Short effects are better decoded at load, which is what happens to every other sound (and to WAV files always). Streaming changes only how a sound is decoded: what plays and when is still decided by your events. Stops, fades and crossfades work the same on streamed sounds.

### Audio effects

Each bus (`Bus::Music`, `Bus::Sfx` and `Bus::Master`) holds an effect chain of up to `MAX_BUS_EFFECTS` (4) effects; extra entries passed to `set_effects` are ignored. `Music` and `Sfx` effects process their own bus before the two mixes meet on `Master`, where `Master`'s chain runs last. An empty chain bypasses processing with bit-identical output, and calling `set_effects` allocates any delay lines up front and resets that bus's effect state so rendering stays lock-free and allocation-free.

```rust
use linterna::audio::{Bus, Effect};

// Muffle music while underwater and add a cavern echo plus reverb to sound effects.
player.set_effects(Bus::Music, &[Effect::LowPass { cutoff_hz: 600.0 }]);
player.set_effects(
    Bus::Sfx,
    &[
        Effect::Echo { delay_ms: 140.0, feedback: 0.45, mix: 0.35 },
        Effect::Reverb { room: 0.7, damping: 0.3, mix: 0.4 },
    ],
);
// Clear a bus's effects when returning to normal play.
player.set_effects(Bus::Music, &[]);
```

The four effects are `Effect::LowPass { cutoff_hz }` and `Effect::HighPass { cutoff_hz }` (second-order biquads, cutoff clamped to `[10 Hz, 0.45 * sample_rate]`), `Effect::Echo { delay_ms, feedback, mix }` (`delay_ms` clamped to `1..=2000`, `feedback` to `0..=0.95`, `mix` to `0..=1`; an impulse plays dry at `1 - mix`, repeats first at `delay_ms` with amplitude `mix`, and scales each following repeat by `feedback`), and `Effect::Reverb { room, damping, mix }` (a small Freeverb-style stereo reverb, all parameters clamped to `0..=1`). Non-finite parameters are treated as a bypass and never produce NaN or infinity. Bus volumes and `AudioPlayer::silence_music` apply after each bus's effects, so muting a bus silences any active echo or reverb tail too. On the browser backend, sounds playing or started while a bus (or `Master`) has effects route through the software mixer alongside streamed sounds, so live effect changes behave the same on desktop and web. `Mixer::set_effects` takes the same arguments when rendering directly into buffers.

## Video

A game plays short Ogg video clips (Theora picture, Vorbis sound) as cutscenes, menu loops or screens in the world. Put the clips in `crates/<game>/videos/`, list them under `"videos"` in `assets.json` and run `cargo xtask assets <game>`, which writes `src/videos.rs` with a `VideoId` per clip and the `VideoSet`:

```json
"videos": { "intro": { "path": "intro.ogv", "captions": "intro.json", "bus": "music", "license": "CC0-1.0" } }
```

Return that set from `Game::videos`, start and stop clips from `tick` with `TickCtx::video` (`Play`, `Pause`, `Resume`, `Stop`, `Seek`, `Volume`), and draw one with `DrawItem::Video`, giving the frame from `ClipMeta::playhead` for the current tick. The game owns the timeline: it records the tick it started a clip and knows when it ends (`ClipMeta::ticks`), so replays, seeks and captures agree. Events emitted during `tick` apply at `ctx.tick() + 1`.

`Play::video_dir` names the folder to read the clips from; `LINTERNA_VIDEO_DIR`, a `videos` folder beside the program and `videos/` in the current folder are tried after it. `Play::captions(true)` shows the clip's cues with the sound captions. `crates/samples/src/video_demo.rs` is a complete example (`cargo run -p samples --bin video_demo`). Web: the browser player decodes on its one thread and fetches clips as it plays, so keep them short and small. Windows has no packaging step for clips yet, so ship the `videos` folder beside the program.

In a `Shell`, clips need nothing extra: they pause under the pause menu and resume with play (a clip the game had paused stays paused), and they stop on quitting to the title or when the run ends.

## Sprites

List your images in an `assets.json` and run `cargo xtask assets <game>` (the crate's folder name under `crates/`, or the path of a crate folder). It packs only that game's images into an atlas and writes a `sprites.rs` with one `SpriteId` constant per image (add `pub mod sprites;` to your crate). Draw one with `DrawItem::Sprite`. A crate that depends on `linterna` gets a table that imports through the facade. `crates/samples` is a working example: its art was drawn with a pixel-art tool, exported as horizontal sprite sheets of 16 by 16 frames, and listed with `"frame": [16, 16]`. A repack rewrites only files whose pixels or text changed, so committing after it never picks up another game's files; `cargo xtask assets --all` repacks every game, and `cargo xtask assets --check` reports any game whose packed files are out of date.

### Aseprite files

`assets.json` can list an `.aseprite` or `.ase` file in place of a PNG, with no `"frame"` size: the file's own frames are packed, each flattened the way Aseprite shows it (visible layers only, with layer and cel opacity), and each tag becomes a clip named after the image and the tag, lowercased, with anything but letters and digits made `_`. A forward tag loops, a reverse tag loops backwards, a ping-pong tag bounces (ping-pong reverse starts from its last frame), and a forward or reverse tag set to repeat once plays once. Every frame keeps the duration you gave it in Aseprite. A file without tags gets one looping clip of all its frames, named after the image. Only Aseprite's normal blend mode is supported; a visible layer using another one is an error that names the layer, as is a file that is truncated or damaged.

```json
{ "images": { "hero": "art/hero.aseprite" } }
```

To pick layers, give the image as an object: `{ "path": "art/stage.aseprite", "layers": ["mid"] }` draws only the named layers (even ones hidden in the file; a named group draws its visible layers), and `{ "path": "art/hero.aseprite", "hide_layers": ["guide", "sketch"] }` draws the visible layers but those. Name one of the two; a name no layer has is an error that lists the file's layers.

An image may carry a normal map, so lights shade its relief (see Normal-mapped lighting): for a PNG, `{ "path": "art/wall.png", "frame": [16, 16], "normal": "art/wall_n.png" }` names a normal map the same size as the image (tangent space, green up, as Laigter or SpriteIlluminator export it), and for an Aseprite file `"normal_layers": ["normals"]` names the layers that are its normal map, which the colour image then leaves out (with `normal_layers`, `layers` and `hide_layers` may both be left out to draw the other visible layers). A normal map is packed as the image `wall#normal`, with no constant of its own; `ATLAS.normal_of(WALL)` finds it.

With tags `walk` and `Hit Back` in `hero.aseprite`, `cargo xtask assets <game>` writes `sprites::clip_hero_walk` and `sprites::clip_hero_hit_back`. They take your game's tick rate, because Aseprite times frames in milliseconds and the clip turns them into ticks without drifting:

```rust
let walk = sprites::clip_hero_walk(Self::TICK_RATE);
// `sprite_frame_at` takes the ticks since the clip started and gives the sprite and which of its frames to draw.
let (sprite, frame) = walk.sprite_frame_at(state.tick - state.walk_started);
out.push(
    20,
    true,
    DrawItem::Sprite {
        center: state.hero,
        half: Vec2Fx::new(Fx::from_int(1), Fx::from_int(1)),
        sprite,
        frame,
        flip_x: false,
        tint: Color::White,
        layer: 1,
    },
);
```

Save the file in Aseprite and run `cargo xtask assets <game>` again to pick up the change. Like PNGs, Aseprite art is built into the game; a debug build started with `.asset_dir("crates/mygame")` draws the repacked pages without restarting, unless a frame changed size.

**Tint and flash.** A sprite's `tint` multiplies its colours, so it can only darken them (`Color::White` keeps them). To make a sprite go white for a hit flash, or any other colour, push it with a flash: `out.push_flashed(Space::World, 20, true, hero, Rgba::rgb(255, 255, 255))`. After the tint, the sprite's colour moves toward the flash colour by the flash's alpha (255 is solid white, 128 about half way, 0 no flash), in linear light, and its own alpha is kept, so the outline of the art stays the same. Fade a flash out by lowering its alpha over a few ticks. It works on `Sprite`, `SpriteRect` and `SpriteEx`, in the world or on the screen, on desktop and the web (WebGPU and WebGL2), and a flashed sprite still takes the lights. Any other item draws as if pushed plainly. For a sprite with a material, `push_material_flashed(space, id, snap, item, material, flash)` flashes what the material returns. A flash and a blend mode cannot both be given to one item; write a material for that.

## Skeletal animation

A skeleton is a tree of bones with images hung on them, animated by turning and moving the bones. It suits characters with many moves made from few images. Linterna plays skeletons deterministically in fixed point, so they replay, roll back and hash like everything else; `crates/samples/src/skel_demo.rs` is a working example, which agents reach as the preview game `skel_demo` (`linterna repl --previews` or `linterna mcp --previews`).

**Import.** Animate in Spine (4.1 to 4.3, export JSON) or DragonBones (5.5, export JSON), or write a `.skel.json` by hand (`docs/skeleton-format.md`). List it in `assets.json` with the folder of its images, and run `cargo xtask assets <game>`:

```json
{
  "images": {},
  "skeletons": {
    "hero": { "spine": "art/hero.json", "images": "art/hero", "scale": "0.0625" }
  }
}
```

`scale` turns the export's pixels into world units (`0.0625` makes 16 pixels one unit). Each image an attachment names is read from `<images>/<name>.png` and packed into the game's atlas; a missing one is an error naming the attachment and the path it expected. A feature Linterna does not play (clipping, path or physics constraints, and the others listed in the format page) is an error naming it, unless you list it under `"ignore"` for that skeleton, which drops it with a warning. The command writes `src/skeletons/hero.skel.json` and `src/skeletons.rs` (add `pub mod skeletons;` beside `pub mod sprites;`), with a `HERO` skeleton, a `register()` and id constants such as `skeletons::hero::anim::WALK` (deref them: `*skeletons::hero::anim::WALK`). `cargo xtask assets --check` reports a changed export.

**Play.** A `Skeleton` is a plain value in your state. Make it in `init`, set animations on tracks, and call `update` once per `tick`:

```rust
use skeletons::hero;

let mut body = Skeleton::new(*skeletons::HERO, 0, Self::TICK_RATE, 0);
body.set(0, *hero::anim::WALK, TrackPlay { looping: true, ..TrackPlay::default() });

// In tick: change animation with a mix of 6 ticks, then go back to walking when it ends.
body.set(0, *hero::anim::HURT, TrackPlay { mix_ticks: 6, ..TrackPlay::default() });
body.queue(0, *hero::anim::WALK, TrackPlay { looping: true, mix_ticks: 8, ..TrackPlay::default() });
body.update(ctx);
```

Tracks apply in order, each on top of the ones below; a higher track with `blend: Blend::Add` adds its movement (an aim layer over a walk) and `weight` scales it. `clear(track, mix_ticks)` fades a track out. `set_flip(x, y)` mirrors the whole skeleton, `set_skins` swaps outfits, and `set_attachment` overrides what a slot shows.

**IK.** An IK constraint turns one or two bones to reach a target. By default the target is its target bone; `set_ik_target(*hero::ik::REACH, Some(point))` aims it at a point in skeleton space instead, and `None` returns it to the bone.

**Events.** Event keys in an animation fire as the playhead passes them; `update` emits each as `ctx.emit(name, instance, int)`, so a footstep sound or a hitbox reads them from `ctx.events()` like any other event. The `instance` you gave `Skeleton::new` tells two skeletons apart.

**Reading bones in `tick`.** `body.pose()` gives every bone's world transform in skeleton space (`pose.bones[bone.index()]`, with `tx` and `ty` its position), so game logic can put a hitbox on a sword tip or spawn dust at a foot. The pose is computed from the skeleton, never stored, so it is always in step. With the scene graph, `scene.follow_bone(node, &pose, bone, at)` keeps a node (a held item, a particle emitter) on a bone.

**Drawing.** In `draw`, `body.draw(&body.pose(), at, Space::World, false, layer, Rgba::new(255, 255, 255, 255), &mut ids, out)` draws one mesh per visible slot, with ids that stay the same from tick to tick; `draw_bones` draws the bones and bounding boxes as lines for debugging. Between ticks the renderer moves each vertex in a straight line from one tick's pose to the next, rather than posing the skeleton again at the in-between time: at 60 ticks a second this cannot be seen, but at a low tick rate a fast swing is drawn along chords, so give games with quick limb swings a normal tick rate.

**Saves and replays.** A `Skeleton` serializes by the skeleton's name and fingerprint, so call `skeletons::register()` in your `SaveGame::prepare` (and anywhere a state is loaded before your game first runs `init`); a save whose skeleton data has changed uses the one skeleton of that name, and loading fails when there is none or several, or when a saved animation, skin, slot or IK count no longer matches. Agents see a skeleton in `state` as its tracks and every bone's position by name.

`linterna skel-bench` times a character of about 40 bones with two tracks and four 200-vertex meshes and prints the figures.

## Colour and see-through shapes

`Color` names the engine's thirteen palette colours, and `Color::Rgba(..)` is any other colour, with alpha (sRGB bytes, 255 opaque), so a game with its own palette keeps it as constants: `const EMBER: Color = Color::Rgba(Rgba::rgb(240, 120, 40));`. In JSON configs a palette colour is its name (`"Yellow"`) and any other is `"#rrggbb"` or `"#rrggbbaa"`. `Rgba` on its own is the colour type of fills, polygons and render plans: `Rgba::new(20, 30, 60, 160)`, `Color::Black.with_alpha(128)` from a palette colour, or `color.rgba()` from any `Color`. `DrawItem::Fill` draws a rectangle or an ellipse (`FillShape::Rect` or `FillShape::Ellipse`) in an `Rgba`, in the world or on the screen, ordered by `layer` with sprites and text, so a dimmed band can sit between the level and the words over it:

```rust
out.push_in(Space::Screen, 9000, true, DrawItem::Fill {
    center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)),
    half: Vec2Fx::new(Fx::from_int(640), Fx::from_int(110)),
    shape: FillShape::Rect,
    color: Color::Black.with_alpha(150),
    layer: 5,
});
```

## Particles

`linterna::game::particles::Emitter` keeps deterministic particles in your state; tick it, burst it from events and call `draw`. Its `EmitterConfig` sets the spawn rate, lifetimes, speeds, gravity, drag, sizes and colour stops, and how they look: a sprite, smooth circles (the default), or with `"shape": "square"` solid squares that snap to an art pixel grid (`"pixel": "0.0625"` for sixteen pixels to a tile) to match pixel art. Colour stops step from one to the next across a particle's life, or with `"smooth_colors": true` blend smoothly between neighbours (stops may be any colour, `"#ff8020"` included). `layer` puts them in front of or behind your sprites. An `Emitter` is `Serialize` and `Deserialize`, so it can live in saved state and restore exactly; the sprite is not saved, so set it again with `set_sprite`.

A 3D game uses `Emitter3d` instead. See the 3D part of this guide.

## Platformer jumps

`Jump` and `JumpConfig` (both in the prelude, from `linterna::game::platformer`) give any platformer the jump touches that make it feel good, so a game only moves and collides its player:

- Coyote time: a jump still works for `coyote_ticks` ticks after running off a ledge (6 by default), once.
- Jump buffering: a press up to `buffer_ticks` ticks before landing jumps on landing (7 by default). Holding jump through a landing does not jump again.
- Variable height: letting go while the jump still rises faster than `cut_speed` cuts it to that speed, so a tap hops and a hold jumps high.
- A heavier fall: `fall_gravity` applies when still or falling, `rise_gravity` going up, capped at `max_fall`.
- An optional hang at the top: while jump is held and the vertical speed is within `apex_speed` of zero, gravity is `apex_gravity`. It is off (`apex_speed` 0) by default.

Speeds are world units per tick, positive up. The defaults are a jump in tiles at 60 ticks a second, about three tiles high, with 6 ticks of coyote time and 7 of buffering. `JumpConfig` is `serde(default)`, so a config file sets only what it changes, with fixed-point fields as raw integers (`65536` is one). Keep one `Jump` per player in your state; it saves with serde and hashes with `h.write(&self.jump)`.

Each tick, tell it whether the player stood on the ground after last tick's move, whether jump is held and the vertical speed, and move by the speed it gives back:

```rust
use linterna::game::serde_fx;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Player {
    #[serde(with = "serde_fx::vec2")]
    pos: Vec2Fx,
    #[serde(with = "serde_fx::vec2")]
    vel: Vec2Fx,
    on_ground: bool,
    jump: Jump,
}

fn tick_player(p: &mut Player, config: &JumpConfig, input: PlayerInput, ctx: &mut TickCtx) {
    let held = input.buttons & buttons::ACTION != 0;
    let step = p.jump.step(config, p.on_ground, held, p.vel.y);
    p.vel.y = step.vy;
    if step.jumped {
        ctx.emit("jump", 0, 0);
    }
    // Move by p.vel and collide as before (for example with `world::move_box`), then set p.on_ground
    // to whether the player now stands on something.
}
```

`can_jump`, `buffered` and `rising` read the state for animation or a debug overlay. A game that is y-down negates the speed it passes in and gets back. `crates/game/tests/platformer_jump.rs` checks the exact windows and heights.

## Hit stop and slow motion

`TimeScale` (in the prelude) freezes or slows your game's own update while the session keeps its fixed ticks, so a heavy hit can stop the action for a few frames, or a near miss can play at a third speed. It counts ticks, never time, so a replay or a seek freezes and slows on exactly the same ticks. Keep one in your state, hash it, and gate your update on it:

```rust
fn tick(state: &mut MyState, inputs: &Inputs, ctx: &mut TickCtx) {
    state.edges.update(inputs);
    state.camera.tick(u64::from(ctx.tick())); // outside the gate, so the shake keeps going during a hit stop
    if !state.time.tick() {
        return; // frozen or slowed this tick
    }
    // ... the rest of the update ...
    if heavy_hit {
        state.time.hit_stop(6); // the next 6 ticks are frozen
    }
    if near_miss {
        state.time.slow_every(3, 45); // for the next 45 ticks, update on every third
    }
}
```

`slow_motion(updates, per, ticks)` takes any ratio below one, such as `(2, 3)` for two thirds speed, spread evenly and starting with an update. The rules when calls overlap: a new hit stop extends rather than stacks (the freeze lasts the longer of what is left and the new length), a new slow motion replaces the current one, and a hit stop pauses slow motion, whose ticks do not count down while frozen. `resume()` ends both. `updates()` counts the ticks the update has run, a clock that stops and slows with the game, so animation clips and tweens timed by it freeze and slow too, while ones timed by `ctx.tick()` keep going. The window and the web player keep drawing during a hit stop: a frozen state draws the same frame again.

## Game feel

A few small pieces make hits land. Each is game state: it saves with serde, hashes with the rest, and plays back exactly in a replay.

- **Screen shake.** `ScreenShake` (in the prelude, and built into `Camera`) holds trauma from 0 to 1 that decays every tick and shakes the view by up to trauma squared times its amplitude on each axis. Add trauma on a hit (`camera.add_trauma(Fx::ONE)` for the biggest hit, less for smaller ones, or `shake.add_trauma` on a shake of your own), call `tick(tick)` once per tick, and draw through `camera.view()` (or `shake.apply(view)`). `Camera::set_shake(seed, amplitude, decay)` tunes it. The offset depends only on the seed, the tick and the trauma, so two runs shake the same way.
- **Sparks at the contact.** `EmitterConfig::hit_sparks()` is a quick radial burst of warm dots: place an `Emitter` with it at the contact and `burst` it on the hit (see [Particles](#particles)).
- **Hit effects of your own.** `HitSparks<T, CAP>` keeps at most `CAP` short-lived effects of your own type, oldest first, in your state. `T` implements `Spark` (the tick it was born on); `push` adds one and drops the oldest when full, `expire(now, lifetime)` removes the finished ones, and `iter` draws them. Call `hash_into` from your hash.
- **Hit stop and slow motion.** `TimeScale` freezes or slows your update for a few ticks; see [Hit stop and slow motion](#hit-stop-and-slow-motion), and keep the shake ticking outside its gate so it keeps going during a freeze.

## Text that reads over anything

`DrawItem::StyledText` is `DrawItem::Text` with an `effect` drawn under the letters in the same layer: `TextEffect::Shadow { color, offset: [2, 2] }` for a drop shadow, or `TextEffect::Outline { color, width: 1 }` for a rim. Offsets are in layout pixels, right and down. The engine's default font is Atkinson Hyperlegible at 12, 16, 20, 24, 32, 40, 48 and 64 px; a font a game packs with `cargo xtask fonts` is embedded as a `FontAsset` (its metrics JSON and its atlas PNG). Text at any other size draws from the font's nearest packed size (the larger on a tie), scaled to the size asked for, so 14 px draws the 16 px glyphs at seven eighths; packed sizes stay sharpest, so pack the sizes a game uses most. `FontId::measure` and `layout` answer only for packed sizes; `FontId::measure_scaled(px, text)` and `scaled_layout` measure and wrap any size as it is drawn. Text that cannot draw at all (0 px, or a font packed at no size) is not dropped silently: the window prints `render: text at N px is not drawn` once (the browser console on the web), and a capture description says so beside the item.

### Font fallback

A `FontId` is a chain: a first font and up to seven fallbacks. Each character is drawn with the first font in the chain that has a glyph for it, and only a character no font has draws the first font's replacement glyph. Line height and baseline always come from the first font, and a fallback not packed at the size the first font draws from is skipped. Name the chain once, as a constant:

```rust
use linterna::prelude::*; // or game::text::{DEFAULT_FONT, FontAsset, FontId}

static TITLE: FontAsset = FontAsset::new(include_str!("fonts/title.json"), include_bytes!("fonts/title.png"));
static CJK: FontAsset = FontAsset::new(include_str!("fonts/cjk.json"), include_bytes!("fonts/cjk.png"));
const TITLE_FALLBACKS: &[&FontAsset] = &[&CJK, &DEFAULT_FONT];
pub const TITLE_FONT: FontId = FontId::new(&TITLE).with_fallbacks(TITLE_FALLBACKS);
```

Then use `TITLE_FONT` wherever a font goes: `DrawItem::Text { font: TITLE_FONT, .. }`, `TITLE_FONT.measure(px, text)` and `TITLE_FONT.layout(..)` measure and wrap with the same per-character choice the renderer draws, so a box sized by `measure` always fits. For the UI toolkit, `Theme::default().with_font(TITLE_FONT)` makes labels, buttons, tabs, fields and rich text use the chain (their sizes snap to the sizes the first font is packed at). The fallbacks list is a `const` because a chain must live for the whole program. Fonts are only those the game embeds: nothing looks up system fonts, so text lays out the same on every machine. A frame draws text in one chain: text items in another font or chain than the first text item's are skipped.

## Split screen, render targets, shaders and post effects

`Game::render` describes how a frame is drawn, apart from what is drawn: cameras with viewports, offscreen render targets, post passes and material parameters. It is called on a cleared `RenderPlan` after `draw` each tick and only reads the state, so it never changes a hash, a replay or the agent's view of the game. A game without it draws exactly as before. `crates/samples/src/tag.rs` (`cargo run -p samples --bin tag`) uses every part:

```rust
fn render(state: &TagState, plan: &mut RenderPlan) {
    // Split screen: one camera per player, each in its half (up to four cameras; Viewport::quadrant for four).
    for (n, half) in [Viewport::LEFT_HALF, Viewport::RIGHT_HALF].into_iter().enumerate() {
        let view = View { center: state.players[n].pos, half_height: Fx::from_int(5) };
        plan.camera(CameraId(n as u8), CameraDesc::new(view).viewport(half));
    }
    // A minimap: a 96x64 target drawn from its own list, shown by a DrawItem::Target in `draw`.
    let map = TargetDesc::new([96, 64], Tag::view(state)).list().clear(Rgba::new(16, 24, 40, 230));
    let dots = plan.target(TargetId(0), map);
    dots.push(1, false, DrawItem::Circle { center: state.players[0].pos, radius: Fx::ONE, color: Color::Red });
    // A CRT finish over everything, the HUD included.
    plan.post(PostStage::Final, PostPass::Crt { curvature: Fx(Fx::ONE.raw() / 5), scanlines: 90, mask: 40 });
}
```

- **Cameras** replace the game's `view`. Screen items draw once, over all of them. The mouse and the sound listener follow the lowest camera id unless one sets `.pointer()` or `.listener()`.
- **Render targets** draw either the world's items in a layer range (`.layers(-2..=3)`) through their own view, or their own list (`.list()`). Draw one anywhere with `DrawItem::Target`, in the world or on the screen. A target may draw only lower-numbered targets inside it.
- **Post passes** run in the `World` stage (under the HUD), the `Final` stage (over it), or per camera and per target. The built-ins are `Bloom`, `Crt`, `Grade`, `Lut`, `Vignette`, `Pixelate`, `Chromatic` and `ColorFilter`; `PostPass::Custom` runs your own. `plan.resolution(Resolution::Fixed { .. })` draws at a fixed low resolution and scales up by whole pixels.
- **Scene transitions** (`ScreenTransition` in the prelude) fade, wipe from an edge (`TransitionShape::Wipe(WipeFrom::Left)` and so on) or close an iris over a few ticks. Keep one in your state with a tick count `now` (ticks run, bumped at the end of `tick`): `ScreenTransition::new(TransitionShape::Iris, Rgba::new(0, 0, 0, 255), now, 20)`, optionally `.center([x, y])` in virtual screen pixels for the iris and `.hold(n)` for the covered ticks after the swap (2 by default). In `tick`, swap scenes when `swap_due(now)` (exactly one tick, the first fully covered one) and drop it once `done(now)`; in `render`, `if let Some(p) = t.post(now) { plan.post(PostStage::Final, p) }` after every other pass. The cover reaches the letterbox bars and hides the HUD, UI, captions and debug overlay too, and over the pass limit the plan keeps it and drops an earlier pass. A colour with alpha below 255 never fully hides the swap. For a plain fade of the scene alone under the HUD, a `PostPass::Grade` with a falling `exposure` in the `World` stage also works.
- **Blend modes** need no shader: `out.push_blended(Space::World, 7, false, spark, BlendMode::Add)` adds the item's colour to what is below. `BlendMode::Multiply` darkens by it (shadows, tints) and `BlendMode::Screen` brightens without passing white; anything pushed another way stays `BlendMode::Alpha`, ordinary see-through drawing. Every item kind takes a mode, in the world or on the screen, on desktop and the web (WebGPU and WebGL2). An item drawn with a material keeps `Alpha`.
- **Materials** are your own WGSL for one sprite. Register the source in `Game::shaders` and draw the item with `push_material`:

```rust
const SHADERS: &[ShaderSource] = &[ShaderSource::material("flash", include_str!("../shaders/flash.wgsl"))];
fn shaders() -> &'static [ShaderSource] { SHADERS }

// In draw: the first of the four per-item values is the flash strength, 0 to 1.
let flash = MaterialUse::new(MaterialId::new("flash"), [strength, Fx::ZERO, Fx::ZERO, Fx::ZERO]);
out.push_material(Space::World, 2, false, sprite, flash);
```

```wgsl
// shaders/flash.wgsl: one function, no bindings. Colours are linear and premultiplied.
fn material(i: LnMaterialIn) -> vec4<f32> {
    let colour = ln_sprite(i);
    return vec4<f32>(mix(colour.rgb, vec3<f32>(colour.a), clamp(i.custom.x, 0.0, 1.0)), colour.a);
}
```

A material file holds `fn material(i: LnMaterialIn) -> vec4<f32>` and a post file `fn post(i: LnPostIn) -> vec4<f32>`, plus any helpers. They read `i.uv`, `i.custom` (the item's four values), `ln_param(n)` (sixteen values per material or pass from `plan.material_params`), `ln_frame.time` and `ln_frame.tick`, and `ln_sprite`, `ln_source` or the two extra textures. The engine checks every shader when the game starts, including that WebGL2 can run it. A shader that fails is reported once as `shaders/flash.wgsl:3:12: parse: ...` and the game keeps going: a material draws the sprite plainly and a post pass does nothing. Nothing panics.

### Edit shaders while the game runs

```rust
linterna::play::<Tag>(TagConfig::default())
    .shader_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders"))
    .run()
```

With `shader_dir` set to a folder that exists, the window reads `<folder>/<name>.wgsl` for each registered shader about twice a second. A saved file that passes the checks draws from the next frame; one that fails prints its error with the line and column and the last good version keeps drawing; deleting the file goes back to the source embedded in the game. While the watch is on, a material that fails draws as magenta and black squares so it is easy to spot. The session is never restarted, so ticks and hashes carry on. The folder above exists only on your machine, so a shipped game simply embeds its shaders; the watch is not available on the web, iOS or Android. `.quality(Quality::Reduced)` picks the cheaper tier (smaller bloom and targets), which WebGL2, iOS and Android use by default.

`linterna::screenshot` draws through the same plan and shaders, and `Screenshots::described` also returns a line naming the plan and any warning or shader fallback, which makes a good test that a shader still draws.

## Menus, panels, dialogs and inventories

`Game::ui` declares the game's widgets for the current state, the way `draw` declares what is drawn. The engine lays them out, draws them over the game (in screen space, layers 100 to 127), and turns clicks, taps, keys and gamepad presses into recorded UI actions (`Inputs::ui`). Your `tick` reads what happened with `ui_tick`, so everything that matters (the open screen, the focus, a held slot, a slider's value) is state, changed only by recorded inputs: replays, the agent and bug reports see the same menus. Hover, tweens and scrolling are presentation and never touch a hash. `crates/samples/src/tactics.rs` (`cargo run -p samples --bin tactics`, and registered as the preview game `tactics` for `linterna repl --previews`, `linterna mcp --previews` and `linterna game-capture tactics`) shows a unit panel, an action menu anchored to a unit on the board, a confirm dialog and an inventory with drag and drop:

```rust
fn tick(state: &mut TacticsState, inputs: &Inputs, ctx: &mut TickCtx) {
    if let Some(event) = ui_tick::<Tactics>(state, inputs, ctx, |s| &mut s.ui) {
        match event {
            UiEvent::Activated(END_TURN) => state.confirm = Some(Ask::EndTurn),
            UiEvent::Moved { from, to } => state.swap_slots(from, to),
            _ => {}
        }
    }
}

fn ui(state: &TacticsState, ui: &mut UiTree) {
    ui.begin(&state.ui);
    // A panel in the safe area's top left corner, clear of notches.
    ui.screen(PANEL, Place::safe(Anchor::TopLeft).offset(16, 16), |n| {
        n.column(|n| {
            n.label(unit.name).class("heading");
            n.progress(hp_fraction).width(Size::Px(200));
        })
        .class("panel");
    });
    // A menu beside a unit on the board: anchored to the world, it follows the unit and the camera.
    ui.screen(ACTIONS, Place::world(tile_center(unit.tile), Anchor::Left).offset(40, 0), |n| {
        n.column(|n| {
            n.button(ADVANCE, "Advance").enabled(ready);
            n.button(ATTACK, "Attack").enabled(ready && in_reach);
        });
    });
    // A modal dialog: only its widgets take input while it is open, and Back closes it.
    if let Some(ask) = state.confirm {
        ui.modal(CONFIRM, Place::screen(Anchor::Center), |n| {
            n.label("End the turn?");
            n.row(|n| {
                n.button(YES, "Yes");
                n.button(NO, "No");
            });
        });
    }
}
```

- **Ids.** `WidgetId::of("bag.slot", 3)` names a widget by key and index; keep them stable across states so focus and a held slot survive. An action for an unknown, disabled or out-of-scope widget is dropped before the tick (`Session::ui_rejection` says why).
- **Text.** A `&str` or `String` label is shown as it is; `t("menu.play")` and `t_args` are looked up in the string tables given to `Play::ui_strings`, so the simulation never formats text.
- **Tabs.** `n.tabs(id, &labels, open)` reports the tab picked as `UiEvent::Changed`. A click or tap picks one, and while the tab bar has the focus, left and right step through the tabs and move on past either end (`.nav(..)` on that side keeps its own target). To change tabs from anywhere on the screen, such as with shoulder buttons, bind buttons and name them as `next_tab` and `prev_tab` in `Play::ui_controls`.
- **Slots.** `n.slot(id, content, accepts)` with `SlotContent { sprite, frame, count, tags }`: dragging with a mouse or finger, or picking up and putting down with keys or a pad, records one `Move { from, to }` when a slot accepts the item's tags. `.alternate()` adds a right click or long press (`UiEvent::Alternate`).
- **Held buttons.** A press belongs to whoever had it first. The button that closes a menu, or picks its last choice, does not reach the game until the player lets go and presses again, and the button that opened a menu does nothing in it. The mouse buttons work the same way, so a game needs no wait of its own after a menu.
- **Theme.** `linterna::play::<G>(config).ui_theme("ui-theme.json")` draws with a JSON theme (colours, text sizes, styles per role and state, a high-contrast variant and cue sounds) and reloads it when the file is saved; an invalid edit prints its line and column and the last good theme stays. In the browser, give the game's entry a function that builds the theme: `GameEntry::new::<MyGame>(name, config).ui_theme(my_theme)`. `ui_theme_json(include_str!(...))` embeds one for the web and iOS. `ui_controls` picks which buttons confirm, go back and change tabs.
- **Sounds.** The theme's `cues` name the sounds for hover, drag, a refused drop and scrolling; the window plays them as events of the game's audio config (`events["ui.hover"]`). They are presentation: never in a replay.
- **Tests and tools.** `UiTree::of::<G>(&state).describe()` lists the tree; `linterna::ui::layout` and `describe_ui` place it as a host does. Captures (`linterna::screenshot`, `game-capture`, F9 reports, the agent's `capture`) draw the widgets settled. A game's own clips, store screenshots and F9 reports use its theme and strings; give a `Screenshots` them with `shots.set_ui(play.ui_host())`, where `play` is the game's `linterna::play(..)`. Without that, and in `game-capture` and the agent's `capture`, they have the default theme and no string tables. The agent's `ui` command lists them and its `step` accepts `{"ui": {"activate": "menu.play"}}` and `{"ui": {"navigate": "down"}}` (see `docs/AGENT-INTERFACE.md`).

### Typewriter text and dialogue boxes

Keep a `Typewriter::new(cps)` (in the prelude) in the state, call `writer.advance()` once per tick, `writer.skip()` on a confirm while `!writer.done(line, TICK_RATE)`, and `writer.restart()` with the next line once it is done. In `Game::ui`, `linterna::game::dialogue::dialogue_box(node, Some("Ferryman"), writer.visible(line, TICK_RATE), writer.done(line, TICK_RATE))` declares a `dialog` panel 90% wide with the speaker, the text so far (room for four lines, so the box keeps its size while typing) and a confirm prompt once done; put it in a `screen` at `Place::safe(Anchor::Bottom)`. It all counts in ticks, so replays type identically. The line must come from your config or state, not from `Strings`, because its length decides what a confirm does; a line that needs more than four lines is cut, so page long speeches yourself.

## Screen readers

Linterna derives an accessibility tree from your `Game::ui` tree, `Layout`, `UiView`, and `Strings`, outside the simulation and never included in `StateHash`. Screen-reader actions (activate, toggle, adjust slider, select tab, pick/move slot, commit text, dismiss modal) enter through the normal `Resolver` and `Inputs::ui` path, so they record, verify, and replay identically to keyboard, mouse, or gamepad input. When no assistive technology is active, `A11yTree::build` is never called.

- **Platform support.** Desktop (macOS VoiceOver, Windows Narrator/NVDA, Linux Orca) and mobile (iOS VoiceOver, Android TalkBack) use `accesskit` and `accesskit_winit` behind the default-on `screen-reader` feature, lazy until assistive tech attaches and guarded so an unavailable API logs once and keeps running. Web (`crates/web`) uses an opt-in DOM/ARIA mirror with dual `aria-live` regions, off until the page calls `set_screen_reader(true)`.
- **Widget defaults and overrides.** Every `ui` widget gets a role, name, value, numeric bounds, state (`focused`, `disabled`, `checked`, `selected`, `expanded`, `modal`, `held`), and actions automatically. Override defaults with `.a11y_role(...)`, `.a11y_name(...)`, `.a11y_value(...)`, `.a11y_description(...)`, and `.a11y_hidden(true)` (hidden is ignored on modals, focused widgets, and ancestors of focusable descendants).
- **Focusable non-UI elements.** Declare map tiles, units, or cards on a table with `n.element(id, label).place(Place::world(...)).width(Size::Px(w)).height(Size::Px(h))`. Elements participate in `focus_order()`, modal trapping, and `Focus`/`Activate`/`Alternate`, emit zero draw items (including no focus ring), and are excluded from flow layout, scroll clips, and pointer hit testing. See `crates/samples/src/tactics.rs` (`BOARD_SCREEN` and `board_unit`) for a complete worked example.
- **Announcements and captions.** Declare localized rules in `Game::announcements()` using `Announcement::polite(event, key)` or `Announcement::assertive(event, key)` (optionally `.sides(left_key, right_key)`, `.cooldown_ms(ms)`, `.range(inner, outer)`, `.with_caption()`), or override/extend them at startup with `Play::announcements(...)` and `Play::screen_reader(on)`. Audio config events in `audio.json` also accept optional `"caption_key"` and `"announce": "polite" | "assertive"` fields (requiring `"caption"` or `"caption_key"`). Announcer-owned events feed base non-directional text into captions (avoiding duplicate lines or double left/right phrasing) and work even when audio hardware is muted or missing.
- **Localization and RTL.** Names, values, descriptions, and announcements resolve through `Play::ui_strings` / `GameEntry::ui_strings` (falling back silently via `Strings::optional` for default role labels and `a11y.dir.left` / `a11y.dir.right` templates). `A11yTree::direction` reflects `locale::direction(&env.locale)` and sets `dir`/`lang` on the web mirror root.
- **Web toggle snippet.** Place a standard HTML button outside `<canvas>` so screen-reader users can opt in immediately:

```html
<button id="sr-toggle" type="button" aria-pressed="false">Screen reader support</button>
<script type="module">
  import init, { set_screen_reader } from "./linterna_web.js";
  await init();
  const btn = document.getElementById("sr-toggle");
  btn.addEventListener("click", () => {
    const on = btn.getAttribute("aria-pressed") !== "true";
    btn.setAttribute("aria-pressed", String(on));
    set_screen_reader(on);
  });
</script>
```

- **Manual verification.** Automated tests snapshot trees headlessly and verify replay determinism; run the per-platform live checks in `docs/accessibility-checklist.md` (including the Android ProGuard/R8 rule for `GameActivity.mSurfaceView`) before shipping.

## The rest of the engine

Everything is reachable through `linterna`:

| Module | What it gives you |
|---|---|
| `linterna::world` | Chunked tile maps, path finding, raycasts, line of sight, noise |
| `linterna::physics` | Rigid bodies, contacts with tile maps, joints, a character controller |
| `linterna::scene` | Node trees with transforms, components and prefabs |
| `linterna::locale` | String tables, plurals, number formatting and text direction |
| `linterna::game` | Cameras, animation clips, particles, parallax, UI panels and text |
| `linterna::nav` | Navigation meshes and path finding on them, including meshes that change |
| `linterna::ai` | Behaviour trees, state machines and a blackboard |

The other modules, those for 3D among them, are listed in [The rest of the engine](site/build/rest-of-the-engine.md).

`Angle` (in the prelude) gives fixed-point `sin`, `cos` and a unit vector with `to_vec`, and `Angle::from_degrees(90)`.

## AI in a game

`linterna::ai` has a `StateMachine` for modes and a `Blackboard` for what an agent remembers. The machine is the rules, built once; each agent keeps a `MachineState` (its current mode) and its own `Blackboard`, both of which serialize and hash, so they live in your state:

```rust
use linterna::ai::{Blackboard, MachineState, StateMachine};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode { Patrol, Chase }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cue { Spotted, Lost }

fn rules() -> StateMachine<Mode, Cue, Blackboard> {
    StateMachine::new()
        .transition(Mode::Patrol, Cue::Spotted, Mode::Chase)
        .transition(Mode::Chase, Cue::Lost, Mode::Patrol)
        .on_enter(Mode::Chase, |board: &mut Blackboard| {
            let alarms = board.get_i32("alarms").unwrap_or(0);
            board.insert("alarms".to_string(), alarms + 1);
        })
}

// The rules are shareable data (`Clone`, and `Send + Sync`), so build them once in a static.
static RULES: std::sync::LazyLock<StateMachine<Mode, Cue, Blackboard>> = std::sync::LazyLock::new(rules);

#[derive(Clone, Serialize)]
pub struct Guard {
    pub mind: MachineState<Mode, Cue>,
    pub board: Blackboard,
}

impl Guard {
    pub fn new() -> Guard {
        Guard {
            mind: RULES.start(Mode::Patrol),
            board: Blackboard::new(),
        }
    }

    /// Call from `tick`.
    pub fn think(&mut self, sees_player: bool) {
        let cue = if sees_player { Cue::Spotted } else { Cue::Lost };
        // `send` refuses a cue with no rule from the current mode (Spotted while chasing); that is fine here.
        let _ = RULES.send(&mut self.mind, cue, &mut self.board);
        self.mind.tick();
    }
}

/// Your game's `hash` calls `h.write(&guard)`.
impl HashState for Guard {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.mind);
        h.write(&self.board);
    }
}
```

`self.mind.state()` is the current mode and `ticks_in_state()` how long it has lasted. `transition_if` adds a rule with a guard that reads the blackboard. `crates/ai/tests/guard_example.rs` is a full example: a guard that patrols, chases what it sees and searches where it lost it.

## Design by goals

Say what play should feel like as numbers, and let the engine check it or find the config values that make it so. Bots play the game headlessly by the thousand, each made human by a skill profile, and a report says which goals are met, with confidence intervals, replays of telling runs and difficulty curves. `crates/pong/pong.goals.json` and `crates/lantern/lantern.goals.json` are worked examples; `docs/goals-format.md` documents every field.

**Write a bot.** A goal bot is a competent player of your game, written once; the engine supplies the skill levels. Implement `goals::Bot<G>` (`start(config, state, slot)` and `intent(state, tick, rng) -> Intent`) behind a `goals` feature of your game crate, keep it deterministic under the tick rules (no floats, clocks, threads or `HashMap` order; randomness only from the `rng` it is given), and register it by name with `.bot(goals::runner::<MyGame, MyBot>("my-bot", "what it does"))?` right after the game in your `Catalog`. Check it first with the `perfect` profile: it should rarely fail, or every number after it is about the bot, not the game.

**Write a goals file.** Name the game, seed, bot slots, the profiles to measure (presets such as `novice`, `average`, `expert`, `slow` and `one_handed`, or your own values), how a run ends, the metrics (time to an event, event counts, a final value, a category, a progress value for curves) and the goals (a percentile, mean or rate against a range). Add `params` (config pointers with a grid) and `budget.max_runs` for a tune.

**Run it.**

```bash
cargo run --release -p app --bin linterna -- goals evaluate crates/pong/pong.goals.json
cargo run --release -p app --bin linterna -- goals tune crates/pong/pong.goals.json
cargo run --release -p app --bin linterna -- goals reproduce .linterna/goals/<folder>/report.json
cargo run --release -p app --bin linterna -- goals query .linterna/goals/<folder>/report.json "/scores/0 >= 3"
```

`evaluate` measures the base config (`--set /pointer=value` tries a change), `tune` searches the parameters and confirms its choice on held-out runs, `reproduce` re-runs a report and checks its digests, and `query` asks a question of every kept replay. `--jobs` sets the threads, `--bench` measures throughput, and `--remote hosts.json` spreads the runs over your own machines (`docs/goals-format.md`, "Remote hosts"). A shared machine, such as a build server, can take goal runs only while it is otherwise idle: give it an idle probe, a command run there before each batch that exits 0 only when it is free; a busy host's share runs locally. The agent has the same as its `goals` command, capped at 20,000 runs a call.

**Read the report.** Each run writes a folder under `.linterna/goals/` named by the file and the report's digest: `report.json` (everything, for tools), `report.md` (for people), `replays/` (the runs that tell most: failures, the fastest and slowest, and the median, watchable with `linterna play <game> --replay <file>`), `curve-<metric>.csv` and `.svg` (how far each profile gets) and heat maps where the game gives event positions. A goal is met when its whole interval is inside the target, missed when it is wholly outside, and uncertain otherwise: raise `runs_per_eval` rather than read an uncertain estimate. A tune names the values it chose and its stop reason; it never changes your config, so applying them is your call. Pong's tune on this file, for example, takes 9,600 runs and a few seconds, and proposes a later-reacting in-game opponent (`bot_reaction_ticks` 22 instead of 8, speed unchanged), which meets the novice and expert goals on held-out runs (LOG DG-14b). Pong's default stays 8; to use the tuned value, check it with `linterna goals evaluate crates/pong/pong.goals.json --set /bot_reaction_ticks=22`, and play with it from a config file that sets `"bot_reaction_ticks": 22` (`linterna play pong --config file.json`); no parameter it may change helps a one-handed player return the ball more, so that goal stays missed, which is the kind of answer a tune is for.

**What the skill layer does, and does not.** A profile delays the bot's intents, not what it sees: the bot reads the present state and its input lands its reaction time later. That gives every change the same reaction time and keeps bots simple, but a bot that steers by exact positions (turning at a corridor's mouth, stepping off a ledge) acts on a decision that is already stale when it lands. Write bots that commit early and tolerate lateness, as a person does: Lantern's pathfinder, written for instant input, turns too late at novice reaction times, so its novices rarely escape even with no wanderers, and its file's goals measure the bot as much as the maze. A missed press stays released until the bot releases the button and presses it again, so a bot that holds a button forever never retries a missed press; release and press again when the press did not take.

## Small helpers

- `ConfigError::range("speed", config.speed, 1, 40)?` checks an integer config field and names it in the error.
- `ButtonEdges` lives in your state and tells you whether a button was pressed or released this tick, not only held.
- `DrawIds` hands out blocks of draw ids, and `DrawList::duplicate_ids()` lists ids used twice in one frame.
- `Camera` saves with serde; `set_keep_half_height(true)` keeps the zoom when the bounds are narrower than the screen.
- `Session::with_state` edits a session's state in a test; a replay saved afterwards only verifies up to that tick.
- In `linterna::world`: `TileMap::from_grid` builds a map from a whole generated grid, `reachable` and `regions` flood fill it, `move_box` slides a box through it, `PathFollower` walks a `find_path` result, `in_view_cone` checks a vision cone, and `draw_tiles_in_view` draws only what a view overlaps.

## A game in its own repository

A game outside this workspace depends on the engine as a git dependency pinned to an engine commit, so its hashes and tests hold until it moves the pin on purpose:

```toml
[workspace.dependencies]
linterna = { git = "https://github.com/Serious-Business-Software/linterna.git", rev = "<engine commit>", default-features = false }
app = { git = "https://github.com/Serious-Business-Software/linterna.git", rev = "<engine commit>", default-features = false }
```

With `default-features = false`, `app` brings none of the engine's own games. The game's repository has:

- `crates/<game>`: the game, depending on `linterna = { workspace = true }`.
- `crates/<game>_web` (for a browser build): a small crate whose `#[wasm_bindgen(start)]` function calls `web::register` with the game's `web::GameEntry` (`GameEntry::new`, `GameEntry::with_saves` for a `SaveGame` (see [Saves](#saves)), or `GameEntry::shell` for a game played inside a `Shell`, plus `.bindings` and audio as it needs), and `web/` with its page. It is built as a wasm module with `cargo rustc --crate-type cdylib`, so it has no `[lib]` section.
- `xtask`: its `main` builds an `app::Catalog` of the game (`app::Catalog::new().game::<MyGame>(include_str!(config), about)`, with `.preview()` and `.audio(..)` as needed) and hands every command it does not handle itself to `app::tool::main(catalog())`. So `cargo xtask game-run <game>`, `cargo xtask play <game>`, `cargo xtask repl` and `cargo xtask mcp` are the engine's command line over that game, and `.mcp.json` points an agent at `cargo xtask mcp`. Its own commands come from `devtools`: `release` (every platform at one version, from `builders` and the `build_web`, `build_apple` and `build_android` crates; see [docs/release.md](release.md)), `web`, `ios` (with signing from the untracked `ios/<Name>/Config/Local.xcconfig`, see [docs/ios.md](ios.md)), `assets`, `audio`, `scan-private` and `hooks`.

To work on the engine and a game together, copy the game's `.cargo/local-engine.toml.example` to `.cargo/local-engine.toml` (ignored by git), point its `[patch]` section at an engine checkout, and run `cargo --config .cargo/local-engine.toml test`: cargo builds the game against that checkout instead of the pin. The patch changes the resolve, so run without `--locked` and restore `Cargo.lock` afterward. Before an engine release, `cargo xtask downstream` in the engine runs every game's tests against the engine checkout the same way. To move a game to a new engine, change the `rev` in its `Cargo.toml`, run `cargo update`, and run its tests.

## 2.5D and 3D games

Linterna's `Game` trait stays single and deterministic for 2.5D and 3D games. Keep all simulation in fixed point (`Vec3Fx`, `QuatFx`, `WorldPos3`) and enable only the opt-in 3D crates your game needs (`linterna` features `d3`, `physics3d`, `skel3d`, `nav3d`). A complete first game and a page on each part are in [docs/site/3d](site/3d/_index.md).

- **Drawing and cameras:** Implement `Game::draw_3d` (pushing `DrawItem3d::Primitive`, `Mesh`, `SkinnedMesh`, `Billboard`, `Light`, `HeightField`, or `TileExtrusion` plus `Camera3d`, `Environment3d`, and `Tonemap3d::Agx` / `Aces`) alongside `Game::draw` for any 2D HUD. Pure 3D games can rely on the default no-op `Game::draw` and `Game::view`.
- **Particles:** Keep an `Emitter3d` in the state, made from a ready effect (`Emitter3dConfig::fire()`, `embers`, `smoke`, `sparks`, `magic`, `dust`, `rain`, `snow` or the three of `explosion`) or your own config. Call `tick` every tick, `burst` from events, `hash` in `hash` and `draw` in `draw_3d`, which pushes one item for the whole effect. See [Particles in 3D](site/3d/particles.md).
- **Gaussian splats:** List a trained `.ply` under `splats` in `assets.json`, run `cargo xtask assets <game>`, and push `DrawItem3d::SplatCloud { pose, scale, cloud, tint, cast_shadows }` in `draw_3d` with a constant from `src/splats.rs`. Splats keep the light they were photographed in: no light or shadow in the game falls on them. For that, set `"lit": true` in `assets.json` and push `DrawItem3d::LiveSplatCloud` with `light: Some(SplatLight3d::default())`, whose `gloss` makes it shine. For a scan that moves with a character, set `"skin"` to the name of its packed model, lay the scan over it with `scale`, `turn` and `move`, and give the same item `skin_pose: skeleton.skin_pose(&rig, out)`. See [Gaussian splats](site/3d/splats.md).
- **Meshes made while the game runs:** Fill a `MeshData3d` (`positions`, `indices`, and if you like `normals`, `colors`, `uvs`), check it with `GeneratedMesh3d::new`, keep it in the state, and push `DrawItem3d::GeneratedMesh { pose, scale, mesh, material, textures, cast_shadows }` with a `clone` in `draw_3d`. To change the shape, make another mesh. `textures` borrows those of a packed model. `RiggedMesh3d::new(mesh, skin)` and `DrawItem3d::RiggedMesh` bend one with a skeleton. See [Meshes made while the game runs](site/3d/generated-meshes.md).
- **Ground that players dig:** Keep a `Field3` in the state, made from a `FieldDef3` with a formula of `Shape3`s. Call `field.edit(&FieldEdit3::carve(shape))` in `tick`, `h.write(&state.field)` in `hash`, and push `DrawItem3d::Field { field, look, cast_shadows }` with a `clone` and the same id every tick in `draw_3d`. Return `field.bytes_beside(&previous.field)` from `snapshot_bytes`. For characters and crates that stand in it, give the field to the physics world with `world.add_field(field, friction)`, dig with `world.edit_field(soil, &edit)` and draw `world.field(soil)`. See [Ground that players dig](site/3d/digging.md).
- **More light:** `out.set_lighting(Lighting3d::default())` in `draw_3d` lets up to 128 point and spot lights shine in each camera's view in place of 8, and lets near surfaces darken and light each other. It is off unless you call it. `Lighting3d::LIGHTS_ONLY` gives the lights alone. `out.set_lamp_shadows(LampShadows3d::default())` lets up to 8 of those with `shadows: true` cast shadows. See [More light in 3D](site/3d/lighting.md).
- **Light in skin:** A material in a `.glb` with both `KHR_materials_diffuse_transmission` and `KHR_materials_volume` lets light in, so shadow edges are soft and warm and ears glow with a light behind them. See [Skin, wax and leaves](site/3d/models-and-animation.md#skin-wax-and-leaves).
- **Large models:** Things out of a camera's view are left out by themselves, with the same picture. A still part of 20,000 triangles or more in a `.glb` is cut into clusters by `cargo xtask assets <game>`, so that each place is drawn with the detail that its distance needs. `"lods": false` turns that off. `"stream": true` loads such a model piece by piece, into the graphics memory that `DrawList3d::set_streaming_memory` allows. See [Large models](site/3d/drawing.md#large-models). The capture passes `"clusters"` and `"detail_levels"` show the pieces and how much detail each has.
- **Drawing less on a slow device:** A game with `const FRAME_COST: bool = true` finds the smoothed time of recent frames in `ctx.cost` in `draw_with` and `draw_3d_with`, and the graphics card's own time where it can be measured. It is for drawing only and never reaches a tick, a save or a replay. See [Drawing less on a slow device](site/3d/drawing.md#drawing-less-on-a-slow-device).
- **Debug lines:** `DrawList3d::push_debug_line(id, DebugLine3d { from, to, color, xray })` draws a line in the 3D picture for a collider, a path or a ray. Use the draw id of the item it is about, so that it moves with it. See [Lines over the picture](site/3d/checking.md#lines-over-the-picture).
- **3D pointer and look:** Return `Some(PointerMode3d::ViewPlane { viewport })` from `Game::pointer_3d` for aspect-scaled cursor ray-picking with `Camera3d::view_plane_ray`, or `Some(PointerMode3d::LockedLook)` with `LookTracker` for first-person / third-person look without rollback spin.
- **3D scenes, physics, animation, and navigation:** Compose `.scene3d.json` levels with `scene3d::Scene3d` (supporting RFC 6901 overrides and `.glb`/`.l3d` assets from `assets3d`), simulate deterministic rigid bodies and `Character3dConfig` / `move_character_3d` with `physics3d`, blend skeletal/morph clips, two-bone/look-at IK, joint limits, spring bones with colliders and wind, and cloth (which a `.glb` can bring, see `docs/joint-rules-format.md` and `docs/cloth-format.md`) with `skel3d`, and build multi-story `NavMesh3d` paths and crowd steering with `nav3d`.
- **3D spatial audio and heat maps:** Call `TickCtx::emit_at_3d(kind, id, value, WorldPos3)` in `tick` so desktop/web runners pan and attenuate by active `Camera3d` `(eye, orientation)`, captions suppress out-of-range sounds and mark `<` / `>` azimuth side, `netplay` verifies 3D event parity across rollbacks, and `goals` projects `(x, -z)` onto 2D heat maps.
- **Try the 3D samples:** Run `cargo run -p samples --features d3 --bin arena_3d` (or `tactics_25d`), and verify 3D levels via `linterna mcp` using `capture` (`pass`: `"color"`, `"depth"`, `"normal"`, `"id"`, `"wireframe"`, `"clusters"`, `"detail_levels"`, `"colliders"`, `"navmesh"`), `inspect_3d` pixel/ray picking, and `spatial_check` (`"grounding"`, `"intersections"`, `"framing"`, `"reachability"`).

## Known gaps

- Content packs and mods work in sessions, replays, saves, `Shell`, the replay queries, tests and `linterna pack` (`build` and `inspect`), but the hosts do not load them yet: the window, the web player, the phone apps and the `linterna mcp` agent server have no pack folder, picker or `packs` argument. Online play does not carry content yet, so a host should not offer it for a session with packs until the room handshake includes the manifest.
- A `TouchMode::Pointer` game ignores extra fingers while the first is down (iOS and web alike), `TouchMode::PointerAndPinch` uses two for zooming only, and `TouchMode::Fingers` gives a game up to five, which has been tried on one iPhone 17 Pro. A contact in a screen edge band is not treated differently.
- Selling: the App Store is tested only against Xcode's test store in the iOS simulator (not on a device, in the Apple sandbox or in a launched Mac app). Google Play is written and builds, but it has not run on a device and no purchase was made. A game sold as a direct download can sell through a server of your own with `store_http`: the engine has only its half, no real payment provider has been tried, and it does not work in the browser.
- Game Center and Google Play Games are written, but nobody has signed in with either, and Play Games has not run on a device; its Kotlin was compiled once and changed since.
- Saves have no screenshot thumbnails. Cloud saves do not run in the web player yet, and the HTTP backend keeps its token in the save store rather than the system keychain.
- Images and sounds are embedded at build time. In a debug build, `linterna::play(config).asset_dir("crates/mygame")` reloads them while the game runs: after `cargo xtask assets <game>` the window draws the new atlas pages (as long as no image changed size; that needs a rebuild), and saving a sound file named in the audio config replaces the sound from its next play. Configs and shaders reload too.
- Video: a paused clip's captions stay drawn over the `Shell` pause menu, and only the desktop has been watched and heard. The web player decodes on its one thread, so long or large clips can stall a frame; Windows is untested for video and has no packaging step for clips.
- New games are not yet listed in the `linterna mcp` agent server or `linterna game-capture`; that needs one `game::<MyGame>(config, description)` entry in the `GAMES` table of `crates/app/src/registry.rs`, and the crate as a dependency of `crates/app`. Tests, `Session` and `linterna::screenshot` need none of that.
