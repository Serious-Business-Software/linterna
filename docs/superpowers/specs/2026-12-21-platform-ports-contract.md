# Linterna platform ports contract (PP)

Status: group A (PP-1 to PP-5) is built on the branch `feat/platform-drawing`, approved by the owner on 2026-12-21 and not merged; what building it changed is marked below and listed under "Learned from group A". Groups B and C are proposed. It is the runtime half of the platform builders contract (PB): a builder packages a game for a system, and a **port** makes the engine run there.

## In one page

A game is written once and never names a system. A system is one crate, its port, that implements one trait. The engine keeps the loop, the camera and layer math, text, menus, saves, sound mixing and every fallback, so a port only supplies what is truly different about its hardware.

```rust
// The whole of a new system's `main`, written by its builder and never by the game's author.
fn main() -> anyhow::Result<()> {
    linterna::set_port(their_switch::Switch::new());
    my_game::play()
}
```

Three things make that work:

1. **One loop.** Today the desktop and phone window and the web player are two separate copies of the game loop. They become one, the **runner**, which knows nothing about windows. A port calls it.
2. **Two ways to draw.** A port with a modern GPU takes the whole frame, as the wgpu renderer does today. A port with anything simpler fills tinted, textured triangles, five functions in all, and the engine turns sprites, text, shapes, meshes and lights into those triangles for it.
3. **A port says what it can do, and the engine adapts.** If a system has no shaders or no light buffer, the engine draws its own simpler version by fixed rules, the same on every port. A game may choose a different look by asking what is available when it draws, but it does not have to.

**Build first:** the drawing half only, with a small software renderer as its first plug-in. It draws Pong and Lantern to a picture through crates that contain neither winit nor wgpu, and no shipped platform changes. If the seam is wrong, it shows there, cheaply.

## Purpose and scope

In scope: the loop, drawing, input, sound output, storage, the clock, vibration and screen readers of a system; what happens when a system lacks a feature; how an outside author tests a port; how a port joins its builder; moving the current platforms onto the same interface.

Out of scope: packaging and signing (PB); purchases and accounts (HS, whose adapters plug in beside a port, see "Neighbouring work"); systems without Rust's standard library (rule 20); 3D, which the engine does not have. When 3D comes it is a new feature flag and a new part of the frame, and a port that only fills triangles will not offer it.

## Current path (checked 2026-12-21 on `develop` 0d2e218, by reading; no Linterna code was compiled)

- **Games are already free of any system, with one exception.** `Game::draw` fills a `DrawList` and `Game::render` a `RenderPlan`, both plain data. The exception is custom shaders, which are WGSL text (`Game::shaders`).
- **The loop exists twice.** `runtime::game_runner::GameRunner` (desktop, iOS, Android) and `web::player::Player` each hold ticks, inputs, sound, saves, menus, captions, dev tools and drawing. By a text match, 216 of the first file's 1,305 substantial lines also stand in the second. Online play adds two smaller loops (`app::online_window`, `web::online::play`), which still lack sound. All four are written on winit.
- **Sound is pluggable.** `PlayOptions::audio` takes any `AudioBackend`. The `audio` crate itself always depends on `cpal`.
- **Input is half pluggable.** `InputBackend` and the engine's own `HostEvent` exist, but `play_configured` builds the desktop, iOS or Android backend itself, so nobody outside can supply one.
- **Saves are pluggable, other storage is not.** `Play::saves_in` takes any `SaveStore`. Achievements and profiles have traits too (`ProgressStore`, `ProfileStore`), but the window is fixed to the file versions.
- **Half the renderer has nothing to do with the GPU.** 26 of the 39 Rust files in `render`, 5,251 of its 10,420 lines, never mention wgpu: camera math, interpolation, layers, text layout, plan resolution. They are out of reach only because the crate as a whole depends on wgpu, and because a few plain types sit in GPU files (`GameFrame` in `compose.rs`, `RgbaImage` in `readback.rs`).
- **Falling back is already the engine's habit.** `plan::resolve_for` drops or clamps what a device cannot do and returns `PlanWarning`s, "never an error". A shader that fails draws its item plainly, and a failed post pass does nothing. This contract extends those rules rather than inventing new ones.
- **A system without threads, files or a blocking clock already works:** the browser. Today the engine handles such differences by naming targets in the code, on 93 lines of `game_runner.rs` alone. Those become facts a port states.

## Decisions

1. **The port owns the outer loop, and the engine gives it a runner to call.** The other way round, an engine loop polling a port, cannot work in a browser or on iOS, where the system calls the app. A console port writes `while runner.frame() != Next::Quit {}`.
2. **Two drawing levels.** Only a whole-frame trait would make every author rewrite text, layers and cameras. Only triangles would throw away the current renderer. The triangle level is an implementation of the whole-frame level, so the runner sees one trait.
3. **The engine owns the fallbacks, the game may override, the port only reports.** If each port chose, the same game would look different on each system for no reason, and every author would solve the same problem again.
4. **The current platforms use the same trait and get no side door.** `runtime` becomes the port for desktop, iOS and Android, and `web` the port for the browser. Their public paths stay, because existing tests never change and games use them.
5. **A port is a separate crate from its builder.** A builder runs on the developer's machine and a port on the system, so one crate could not compile for both. Registering the builder still brings the port (rule 18).
6. **Rejected: move to a different window or graphics library that covers more systems.** It moves the limit rather than removing it, and closed systems could still never be added from outside.

## Crate ownership

| Crate | Owns | Must not depend on |
| --- | --- | --- |
| `render_core` (new) | The GPU-free half of `render`: `GameFrame`, `FrameReport`, plan resolution, cameras, frame building, text, `RgbaImage`, page decoding. Shader checks and post passes stay in `render`, because they need naga and WGSL | wgpu, winit, naga |
| `port` (new; on `game`, `render_core`, `ui` and `audio`) | `Port`, `Runner`, `Parts`, `ScreenInfo`, `Renderer`, `Canvas`, `CanvasRenderer`, the software canvas, the engine's `HostEvent` and `InputBackend`, `port::conformance` | wgpu, winit, cpal, gilrs |
| `runner` (new) | The one loop, from `GameRunner` and `Player`, and the neutral modules of `runtime` it uses | the same |
| `game` | `Features`, `DrawCtx::features`, `Game::render_on`, `Game::NEEDS` | wgpu, winit (as now) |
| `render` | The wgpu renderer; re-exports `render_core` at today's paths | winit |
| `runtime` | The winit port for desktop, iOS and Android; re-exports `runner` at today's paths | no change |
| `web` | The browser port | no change |
| `audio` | As now, with `cpal` behind a feature that is on by default | no change |

Three new members, each needing `--allow-new-member`. No new outside dependency.

## Contract seam

Signatures omit derives and bodies.

### What a system supplies

```rust
/// One system. It may live in a private repository; nothing in the engine names it.
trait Port {
    fn name(&self) -> &str;                                       // "switch"
    fn open(&mut self, app: &AppInfo) -> Result<Parts, PortError>;
    /// Opens the screen and calls `runner` until it says `Next::Quit` or the system closes the app. A browser
    /// port returns at once and goes on calling from its own callbacks.
    fn run(self: Box<Self>, runner: Box<dyn Runner>) -> Result<(), PortError>;
}

/// The game's fixed facts: name, screen shape, orientation, touch mode, tick rate, shaders and quality.
struct AppInfo { /* .. */ }

struct Parts {
    clock: Box<dyn Clock>,                        // the only required part
    audio: Option<Box<dyn AudioBackend>>,         // none: silent, captions still work
    input: Vec<Box<dyn InputBackend>>,            // devices to poll; events the loop receives go to `Runner::input`
    stores: Stores,                               // `Stores::none()` keeps nothing; `Stores::one(store)` keeps all three kinds
    haptics: Option<Box<dyn Haptics>>,            // none: no vibration
    screen_reader: Option<Box<dyn ScreenReader>>, // none: no spoken menus
    threads: bool,                                // false: saves are written on the frame, as in a browser
}

/// Never goes backwards. `HostClock` is today's trait for the date, the wall clock and random seeds.
trait Clock: HostClock { fn now_ns(&mut self) -> u64; }
```

`Parts` is `#[non_exhaustive]` with a constructor from the clock, so a later part breaks no port.

### What the engine gives it

```rust
/// The game, ready to be driven. Implemented once, by the engine.
trait Runner {
    fn screen_opened(&mut self, screen: ScreenInfo, renderer: Box<dyn Renderer>);
    fn screen_changed(&mut self, screen: ScreenInfo);  // size, covered edges, phone or not
    fn screen_closed(&mut self);                       // Android takes the window away; the game stays
    fn input(&mut self, event: HostEvent);
    fn background(&mut self);
    fn foreground(&mut self);
    fn frame(&mut self) -> Next;                       // Draw, WaitUntil(ns), or Quit
    fn title(&self) -> String;
}
```

### Drawing

```rust
/// Level 1: draws whole frames. The wgpu renderer is one.
trait Renderer {
    fn features(&self) -> Features;
    fn resize(&mut self, screen: ScreenInfo);
    /// Draws and shows `frame`. `Ok(None)` when the screen could not be drawn just now.
    fn draw(&mut self, frame: &GameFrame) -> Result<Option<FrameReport>, RenderError>;
    fn read(&mut self) -> Option<RgbaImage> { None }   // the last picture, for tests and screenshots
}

/// Level 2: fills triangles. `CanvasRenderer<C>` is a `Renderer` for any `Canvas`.
trait Canvas {
    fn blend_modes(&self) -> bool { false }            // Add, Multiply and Screen; nothing else is a canvas's to say
    fn resize(&mut self, size: [u32; 2]);
    fn texture(&mut self, id: TextureId, image: &RgbaImage) -> Result<(), RenderError>;
    fn begin(&mut self, clear: Rgba);
    fn triangles(&mut self, batch: &Triangles);        // corners with colour and texture position, a texture, a clip, a blend
    fn present(&mut self) -> Result<bool, RenderError>;
    fn read(&mut self) -> Option<RgbaImage> { None }
}

/// What a system can do beyond tinted, textured, see-through triangles, which every system must do.
#[non_exhaustive]
struct Features {
    pixel_lights: bool, shadows: bool, normal_maps: bool,
    materials: bool, post_effects: bool,
    targets: bool, blend_modes: bool,
}
```

`Features` is a new type rather than new fields on `DeviceCaps`, because more than ten existing test files spell out every field of `DeviceCaps` and may not change.

These shapes were tried in a small standalone program, with stand-in types and no Linterna code: one runner was driven by a loop the port owns, by callbacks that take the screen away and bring it back, and by a browser-style start where the renderer arrives late. All three ended on the same state and the same picture.

## Rules

### When a system lacks something

1. The engine applies this table, for every port. Whatever changed is in the `FrameReport`, which the runner prints once.

| Missing | What the player sees | Today |
| --- | --- | --- |
| Custom material shader | The sprite, plain | same rule for a failed shader |
| Custom post effect | No effect | same rule |
| Built-in post effect (bloom, CRT, vignette, colour filter) | No effect | new |
| Scene transition | A fade drawn as a rectangle over everything, so the scene swap stays hidden | new |
| Light buffer | Triangles are cut finely enough for the smallest light that reaches them, lit at their corners and blended in between. Beside the light buffer the difference is hard to see | new |
| Light over a lower camera's picture | Multiplied by the light. Without blend modes, darkened by the light's mean level, so its colour is lost there | new |
| Cast shadows | Lights without shadows | same rule when a frame has too many edges |
| Normal maps | Flat lighting | same rule for unmapped sprites |
| Render targets | Items that show one are left out | same rule for a dropped target |
| Add, Multiply, Screen blending | Ordinary see-through drawing | new |

2. There is no "no lights" level: every system can tint, so lit corners are the floor, and a dark game never turns into a fully lit one.
3. **A game may choose its own look.** `DrawCtx::features` tells `draw_with` what the screen can do, and a new `Game::render_on(state, ctx, plan)`, which calls `render` unless overridden, tells the render plan the same. A game could draw a painted glow where there are no lights.
4. **Features never reach a tick.** They are in no input, state, hash, save or replay, so a replay from one system plays exactly on another.
5. **A game may refuse a system.** `const NEEDS: Features`, empty by default, is for a game that would be unfair or broken without something, such as stealth that depends on shadows. The runner then says what is missing instead of starting.
6. Two systems are not pixel for pixel the same. Positions, layers, clipping and text layout must match, because the engine computes them. Colour blending and edges may differ.

### Custom shaders

7. WGSL stays the one language a game writes. A level 1 port translates it, as wgpu does now, or loads versions its builder compiled from `shaders/<name>.wgsl`, matched by the shader's name. A shader it has no version of falls back by rule 1.

### Keeping the current platforms as fast and as they are

8. The wgpu renderer receives the same `&GameFrame` it receives today. The seam adds one indirect call a frame and copies nothing. `CanvasRenderer` is never used where wgpu is.
9. A frame on an existing platform draws byte for byte as on the parent commit. Golden pictures, state hashes and the frame budget benchmark stay as they are, and none is re-recorded.
10. Where the two loops differ today (the browser waits for focus, can be paused by its page and reports its status), the difference becomes a setting of the runner. No step may quietly pick one side.
11. Existing files stay where they are: each current port supplies its present stores, so no player's save moves.
12. The horde benchmark's own window (`app::runner`) keeps drawing straight to wgpu. It is a measuring tool, not a way to play a game.

### Parts

13. `Clock` is required. Without sound, storage, vibration or a screen reader the game still plays. Without any input it can only be watched.
14. Images and sounds stay embedded in the game and are decoded by the engine, so a port reads no asset files. Packed pages are up to 2048 pixels a side; a canvas that cannot take one returns an error naming the size, and the game does not start.
15. `render_core`, `port` and `runner` never call the file system, threads, the environment or the system clock. They ask a part. The one exception is `RgbaImage::write_png` and `write_png_opaque`, which existing code calls as methods of the type and a port need not. A text check in the gate enforces it, since such calls compile everywhere and fail only on the device.
16. On a target that winit and wgpu do not serve, `runtime` compiles without them and has no built-in port. A game keeps its one `linterna` dependency line. Starting it with no port set is an error that says so. One type differs there: `bindings::InputSource::Key` holds winit's key type today and must hold the engine's own on such a target. Bindings written as text (`"key:ArrowLeft"`) are unaffected.
17. `unsafe` stays forbidden in the engine. A port outside the repository needs it to call its system's kit, and sets its own rule.

### One step with the builder

18. A game adds a system with PB's one line, `.with(their_switch::Builder)`. The builder's `prepare` writes a small wrapper crate that depends on the game and on the port at the builder's own version, sets the port and calls the game's existing `play()`, as the Android wrapper does today. `linterna::set_port` is what `Play::run` uses when it is set, so no game's code changes. With a port set this way, `Play::saves`, achievements and profiles use the port's stores, and the development files a game names (config, shader and asset folders, bug reports) are ignored: today a game leaves them out only on iOS and Android, by name.
19. A family is published as two crates in one repository, a builder and a port. Neither works without the other.

### What is out of reach for now

20. **A system must have Rust's standard library.** The `Game` trait itself needs it, through `serde_json`, `schemars`, strings and hash maps, and so do the crates under it. By the Rust project's own list, read on 2026-12-21:

| Reachable in principle | Not reachable now |
| --- | --- |
| Windows 7 and UWP, PlayStation Vita (full library, lowest support tier) | The public homebrew targets for Switch, PSP and PlayStation, PlayStation 3, and Game Boy Advance class chips (no standard library) |
| Windows, Linux, macOS, iOS, Android, the web (served today or by winit and wgpu) | Nintendo 3DS (support listed as unknown) |

   The lowest tier has no ready-made library, so those builds need a nightly compiler, which the engine's process does not allow for its own crates (6.1d) but a port's author may use. The licensed kits for Switch, Xbox and PlayStation are under NDA, and nothing public says how Rust runs on them. Their port authors must confirm the standard library first. Splitting the simulation off for smaller machines would be its own contract.

## Testing a port

`port::conformance` has two halves, because a console cannot run `cargo test`.

**On the author's computer**, against the real types:

1. `check_canvas` or `check_renderer` draws a fixed set of scenes. Those every system must draw, one per item kind, are compared with the software canvas within a tolerance, and those for a feature with pictures kept from the wgpu renderer. It needs `read`.
2. **Features are honest.** A scene for each declared feature must differ from its fallback, and each undeclared one must equal it.
3. `check_stores` covers atomic replacement, missing, damaged and refused documents, reusing the launch suite's store checks.
4. `check_loop` runs the port with a recording runner and fails on a frame before the screen opens or after it closes, a zero size, a clock that goes back, or a missed `background`.

**On the device**, `DeviceCheck`, an ordinary Linterna game the author builds with their own builder:

5. It steps through the scenes, asks the tester to press each control, plays each kind of sound, saves, asks to be sent to the background and back, and shows pass or fail for each.
6. It replays a recorded Pong match and compares the final hash with the one recorded in the repository, which catches a processor or compiler that computes differently.

The engine runs 1 to 4 on its own ports: wgpu, the software canvas and a scripted port.

## Neighbouring work

- **Builders (PB).** Needs four small changes: the wrapper of rule 18 as part of `prepare`; the wrapper named as the package a builder compiles, since it is not the game's own; its table's wording, because input and the achievement and profile stores have traits but cannot be supplied from outside yet; and its line that a port's contract is separate work, which can now point here.
- **Services, store and accounts (HS).** HS-6 and HS-9 add the service host to the desktop loop and then to the web player. With one runner that is one step, not two. If HS goes first, its code simply moves with the loops. Store and account adapters stay separate crates and are not parts of a port, though a console family may ship one.
- **Open branches** (cloud proxy settings, the iOS privacy manifest, starter draw ids) touch none of these files.

## Steps

Each is one gated commit of at most 300 changed source lines, split if it grows. A file moved without edits counts as zero lines. PP-1, PP-6 and PP-9 keep behaviour while moving code, so they need the reviewer's `--refactor`; the new crates need `--allow-new-member`.

| Step | What | Shown by |
| --- | --- | --- |
| **A: drawing, no shipped platform changes** | | |
| PP-1 | `render_core`: the GPU-free files move, `render` re-exports them. Several commits | Every existing render test, unedited |
| PP-2 | `port`: `Features`, `Renderer`, `Canvas`, and the software canvas | Triangles, clips and blending against hand-computed pixels |
| PP-3 | `CanvasRenderer`: shapes, sprites, text, fills, meshes, layers, cameras | A scene of every item kind against the wgpu capture |
| PP-4 | The fallbacks of rule 1, item lights included | One scene per missing feature |
| PP-5 | **The proof:** Pong and Lantern drawn to a PNG, and a test that the crates used contain neither winit nor wgpu | The two pictures, beside today's |
| **B: one loop** | | |
| PP-6 | The desktop and web `Gfx` become `Renderer`s | Goldens and frame budget unchanged |
| PP-7 | `Port`, `Runner`, `Parts` and `Clock`; the input types move to `port`; `cpal` becomes a feature | Builds with it off |
| PP-8 | `runner`, driven by a scripted port. The loop gets its first tests without a window | Scripted runs match today's hashes |
| PP-9 | Desktop moves over, then iOS and Android, then the web, then online play. One platform a step; the old loops go | Each platform's checks, on a real phone for the mobile ones |
| **C: open to others** | | |
| PP-10 | `set_port` and rule 16 | A game builds with no built-in port |
| PP-11 | `DrawCtx::features`, `Game::render_on`, `Game::NEEDS` | A sample that picks its own fallback |
| PP-12 | `port::conformance` and `DeviceCheck` | The engine's own ports pass; a port made wrong on purpose fails each check |
| PP-13 | The builder's wrapper (with PB) and the guide's "Write a platform" page, with a template | The template port, in its own repository, runs Pong |

After A, stop and look: it costs the least and answers whether the seam is right. B is the largest and riskiest part, because it touches every shipped platform. C is what outside authors need.

A real console port comes after C and needs that maker's approval and kit.

## Learned from group A

Built and measured on 2026-12-21 against `develop` bfb8cdc, on Linux with a software Vulkan driver.

- **The seam holds.** Pong and Lantern draw, unchanged, through a port that has no graphics library and no blend mode but see-through. Pong's pictures equal wgpu's in every pixel. Lantern's differ in at most 0.53 percent of pixels, each a sample exactly between two texels, which graphics drivers also decide differently from each other.
- **A canvas says less than planned.** Lights, shadows, shaders and targets can never go through triangles, so asking a canvas about them made no sense. It answers only whether it has the other blend modes, and `CanvasRenderer` answers the rest.
- **Lights came out better than planned.** One tint an item made a large floor one flat colour. Lit corners need nothing more from the system and match the light buffer within 4 levels in over 98.5 percent of a test room's pixels. They cost triangles: a full-screen floor under a small light is cut into up to 4,608.
- **A fixed resolution is not made of big pixels.** A canvas cannot draw into a small picture and enlarge it, so the scene is drawn enlarged, with edges finer than its pixels.
- **`Features` starts in `port`** and moves to `game` with PP-11, the first step that shows it to a game.
- **Not covered yet:** atlas pages swapped while the game runs, a canvas whose textures are smaller than an atlas page (2048 pixels), and speed. The software canvas is a reference, not a fast renderer.

## Owner decisions

1. **Who decides the simpler look?** Proposed: the engine, by the table in rule 1, and a game may override it (rule 3).
2. **May a game refuse to run where something is missing?** Proposed: yes, off by default (rule 5).
3. **Leave out systems without Rust's standard library?** Proposed: yes, for now (rule 20). Including them would mean reworking the `Game` trait that every game implements.

## Sources

- Linterna `develop` at 0d2e218, its process and earlier contracts; the PB and HS designs beside this file.
- The Rust project's [platform support list](https://doc.rust-lang.org/rustc/platform-support.html), read 2026-12-21.
