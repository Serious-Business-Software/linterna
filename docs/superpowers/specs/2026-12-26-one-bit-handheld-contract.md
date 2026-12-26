# One-bit handheld contract (PD)

## Purpose and scope

A game written with the engine's `Game` trait can be made, run, captured and tested on a computer at 400 by 240 in black and white, and everything it needs to run on a small handheld is ready except the few lines that talk to the hardware. The first handheld is Playdate: 400 by 240 pixels, one bit each, a crank, two buttons, a direction pad and a microcontroller with no operating system for Rust's standard library to sit on.

This is the runtime half. The packaging half is `crates/build_playdate`, a `builders::Builder` that asks the project with the device crate to build and pack a game (see [What the packaging plugs into](#what-the-packaging-plugs-into)).

Reviewed once on 2026-12-26 by an adversarial reviewer, who found one blocker and eight major problems and approved it once they were fixed; this version answers each one.

Outside this contract: grayscale and colour handhelds, 3D, video, online play, the accelerometer, the microphone, the system menu's own items, high-score services, and compressed sound.

## In one page

```rust
impl Game for MyGame {
    const SCREEN: Screen = Screen::new(400, 240);
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    const CRANK: bool = true;
    const TICK_RATE: u32 = 30;
    // Config, State, init, tick, hash and draw as in any other game.
}
```

- On a computer the game opens in the normal window, takes normal captures, records normal replays and runs under the agent. The picture is made by the same one-bit renderer the handheld uses, from the same draw call with the same draw context, so what is on the screen is what the handheld shows. Only the engine's own overlays (console, toasts, captions) are drawn over it.
- On a handheld the game's library is compiled without the standard library and run by `handheld::Runner`, which knows nothing about any one device. The device supplies one small trait, `handheld::Device`.

## Fixed rules

1. **Nothing names a device.** `game`, `render_mono`, `handheld` and `runtime` say one-bit, crank and handheld. A device's name appears only in its adapter crate, its builder, and guides.
2. **Off until asked.** `Game::ONE_BIT` is `None` and `Game::CRANK` is false by default. A game that sets neither draws, records, hashes and replays byte for byte as before.
3. **The same game code.** There is no second `Game` trait, `Session` or number type. A replay recorded on a computer gives the same hash at every tick in the build without the standard library.
4. **Input is recorded.** The crank is a field of `Inputs`, in whole numbers. `tick` never reads a device.
5. **One renderer, and it is not state.** The one-bit picture is made from the `DrawList` after the tick. It uses `core` and `alloc`, whole numbers only, no unsafe code, and does not allocate once warm.
6. **Nothing is dropped in silence.** Whatever the one-bit renderer, the portable sound or the runner cannot do is counted and named in a report a person and an agent can read.
7. **Unsafe code stays in one small crate per device.** `handheld` and `render_mono` forbid it. The adapter crate waits for the owner's approval.

## A game that targets one bit

`game::one_bit`:

```rust
pub struct OneBit { pub tone: Tone }
pub enum Tone {
    /// A pixel is white when its brightness is at least this.
    Threshold(u8),
    /// Greys become a fixed 8 by 8 pattern of black and white pixels.
    Pattern,
}
impl OneBit { pub const PATTERN: OneBit; pub const THRESHOLD: OneBit /* 128 */; }
```

`Game::ONE_BIT: Option<OneBit>` and the existing `Game::SCREEN` say everything: the picture is exactly `SCREEN.size` pixels, one screen unit is one pixel, and a row is padded to a multiple of 32 pixels, so 400 pixels are 52 bytes with the leftmost pixel in the top bit. **A set bit is white.** An adapter for a device that works the other way inverts when it copies.

## What works without the standard library

`fixed`, `content` and `game` get a default feature `std`. A game's own library depends on them with `default-features = false`. Without `std`:

| Works the same | Not there |
| --- | --- |
| `Game`, `Session`, `Inputs`, `TickCtx`, hashes, replays, moments, saves, text, `DrawList`, particles, platformer, shell, widgets' trees, content packs from bytes | content packs from folders, regression and bug-report files on disk, `save::SharedStore` (it locks between threads) |

- `std` is on by default, so no other crate changes.
- A game crate that also opens a window puts its `linterna` dependency behind its own default feature `desktop`; the rest of the crate uses `handheld::prelude`. A game never needs the facade on the device.
- `once_cell` (its `race` module, which needs only `alloc` and atomics) stands in for `OnceLock` when there is no `std`. It is already in `Cargo.lock`, and the gate must approve it before a crate uses it.
- `world` (tile maps) uses 64-bit atomics that a 32-bit microcontroller lacks, and stays on `std` in this contract. A one-bit game draws its tiles as sprites; `render_mono` has a fast path for them.

## The crank

`game::crank`:

```rust
pub struct Crank {
    /// Hundredths of a degree, 0 to 35999: 0 is straight up, growing clockwise.
    pub angle: u16,
    /// How far it turned since the last tick, in hundredths of a degree, clockwise positive.
    pub change: i16,
    /// Folded away.
    pub docked: bool,
}
```

- `Inputs::crank: Option<Crank>`, left out of the JSON when `None`, so old recordings do not change and old replays load. `None` means no crank: the game does not ask, or the host has none. A game must stay playable without one, by the direction pad for example.
- `Inputs::clamped` brings `angle` below 36000.
- When one frame runs several ticks, the first gets the whole `change` and the rest get zero, as with `Motion::turned`. When a frame runs none, the change is kept for the next tick. `change` stops at 327.67 degrees either way, and the rest is dropped, not saved.
- Turning is thrown away whenever the game is not taking input: suspended, paused by the system, a console or rewind open. While docked, `change` is 0 and `angle` holds.
- Helpers a game keeps in its state, with serde and `HashState`: `Notches::new(per_turn)` gives whole clicks turned this tick and keeps the remainder. `Crank::degrees`, `turned`, `facing` and `direction` convert to the engine's numbers.
- Online play drops the crank, as it drops motion.

On a computer, for a game with `CRANK`, the wheel turns the crank 15 degrees a step (finer on a trackpad, by the distance scrolled) and `[` and `]` turn it steadily at 180 degrees a second. The sampler, `runtime::input::CrankKeys`, is plain code tested without a window. Such a game still receives the wheel in `Inputs::mouse`. Docking has no stand-in key; tests and the agent set it. The web player has no stand-in in this version, and the guide says so.

## The one-bit renderer

New crate `render_mono`, depending on `fixed`, `game` and `miniz_oxide`.

```rust
pub struct Frame { /* width, height, stride, bytes */ }
pub struct Scene<'a> { list: &'a DrawList, view: View, background: Option<Color> }
impl Renderer {
    pub fn new(size: [u16; 2], look: OneBit) -> Renderer;
    /// Decodes an atlas or font ahead of time, so the first frame that uses it is not slow.
    pub fn warm(&mut self, sprite: SpriteId); pub fn warm_font(&mut self, font: FontId);
    pub fn draw(&mut self, scene: &Scene) -> &Frame;
    pub fn report(&self) -> &Report;   // what the last frame could not draw, by kind and count
    pub fn work(&self) -> Work;        // items, spans and pixels touched by the last frame
}
```

**Where things land.** `half_height` of the view is exactly half the screen's height, so a world unit is `height / (2 * half_height)` pixels. The colour renderer always shows at least a 16 by 9 view; this one does not, because the picture is the whole screen. The camera is rounded to a whole pixel first and every edge is rounded on its own, half up, so neighbouring tiles share an edge and never leave a gap or shimmer against each other. Screen items use one pixel per unit.

**Order.** World before screen, then layer, then list order, as in every other renderer.

**Black and white.** Brightness is `(77 r + 150 g + 29 b) / 256` on the sRGB bytes, after tint and flash. 243 and up is always white and 12 and below always black, so solid art has no stray pixels. Between them, `Threshold` compares and `Pattern` compares with an 8 by 8 Bayer matrix. No background means white.

**Patterns stay still.** A moving sprite carries its pattern with it: the matrix is anchored to the item's own top-left pixel, or to its centre once it is turned, and a mesh's to its origin. Fills, shapes and strokes in the world are anchored to the world (the camera's whole-pixel offset), so ground does not crawl when the camera moves, and those on the screen to the screen. Grey tiles whose drawn size is not a multiple of 8 pixels can show a seam in the pattern where they meet; draw them at a multiple of 8, or as black and white art.

**Alpha and blends.** Alpha is coverage: pixels are kept or skipped by a matrix of the same kind whose half tone is alternate rows instead of a checkerboard, so tone and coverage do not line up and a half-clear shadow over a half grey is a quarter grey. In `Threshold`, a pixel is kept at half alpha or more. `Add` and `Screen` can only turn pixels white; `Multiply` only black.

**What draws.** `Rect`, `RectEx`, `Circle`, `Number`, `Sprite`, `SpriteRect`, `SpriteEx`, `Text`, `StyledText`, `Fill`, `Polygon`, `Polyline`, `Mesh`, with clips, tint, flash and blends. Sprites use nearest sampling, and turned shapes and sprites are drawn by inverse mapping per row. Text is laid out by the same rules as everywhere, at the nearest packed size, and sampled to the asked size by the nearest pixel, so text at a packed size (12, 16, 20, 24 and up in the default font) is exact. A layout pixel is one unit, so world text grows with the view. A glyph pixel is ink at half coverage or more: letters are never patterned, only made black or white by their colour at half brightness.

**What does not**, each named in the report: lights, ambient light below full, occluders, materials, render targets, video, 3D lists, widgets (`Game::ui`), and a render plan that is not the default. An item with a material draws plainly.

**Cost.** Art made only of pure black, pure white and clear pixels is drawn 32 pixels at a time in any tint, flash, alpha and blend: the colours that its black and its white become are two 8 by 8 patterns, and each word picks from them. At exactly twice its size it is as fast, and at any other size each pixel is only looked up. Images with greys and turned images are worked out pixel by pixel, which takes about twenty times as long; `Work::dots` counts those. An atlas page of such art can be a `game::one_bit::BitPage`, two bits a pixel, which is drawn from where it is in the program and takes no memory; `cargo xtask assets` writes one when it can and the game depends on `handheld`. A PNG page is decoded a row at a time, once for all the frames on it, and `DrawList::prepare` has it decoded a little with each picture before it is needed. Its frames are kept at two bits a pixel, or two bytes when they have greys. The engine's default font is drawn from bits in the program too; any other font is decoded once and kept at one bit a pixel. `Report::memory` gives the bytes held. The budget test counts work, not time, so it is the same on every machine: a full screen of 375 16-pixel tiles, 60 sprites and a line of text must touch fewer than four times the screen's pixels, and its images and font must fit in 256 KB. That it takes no memory once warm was measured by hand with a counting allocator, which needs unsafe code and so cannot be a test here; the test checks that nothing is read twice. Laying out text reuses one buffer.

## Making the game on a computer

- `render_mono::Painter` draws a game's state, on every host the same way, and names everything the picture leaves out. `runtime::one_bit` uses it to turn a session into an image without a GPU, for tests, examples and `linterna::one_bit::save_png`.
- `Screenshots`, and so the agent's `game-capture`, clips and bug reports, use it for a game with `ONE_BIT`. The picture is scaled by the largest whole number that fits the asked size and centred on black; the default size is the screen's own.
- The window draws the same frame as one image (`runtime::one_bit::Display`), scaled the same way through `ScreenFit::Whole`, so the pointer and the overlays land where the pixels are, under the engine's overlays (console, toasts, captions). Items are not blended between ticks, because a handheld does not do so either.
- Every host fills the list with `Game::draw_with` and one context, `render_mono::draw_ctx::<G>(tick)`: a plain device, no saved record, and a view that is exactly the screen. Widgets are left out on the computer as they are on the device, so a menu never vanishes only on the hardware; a game draws its menus itself. (`Shell` is laid out for the landscape screen and does not fit this one.)
- The first time a kind of item cannot be drawn, the window prints one line naming it. A capture carries the same line in its description.

## The portable runner

New crate `handheld`, without the standard library, depending on `fixed`, `game` and `render_mono`.

```rust
pub trait Device {
    fn now_micros(&mut self) -> u64;                    // never goes back
    fn unix_millis(&mut self) -> u64;                   // the date for saves, 0 when unknown
    fn buttons(&mut self) -> Buttons;                   // held, and pressed since the last call
    fn crank(&mut self) -> Option<CrankReading>;        // angle in hundredths of a degree, docked
    fn show(&mut self, frame: &Frame, rows: RowSpans);  // copy these rows to the display
    fn files(&mut self) -> &mut dyn Files;              // read, write, rename, remove, list; whole files
    fn log(&mut self, line: &str);
}
```

- **Making one.** `Runner::new(config, seed)`, then `.with_sounds(bank)` and, for a game that implements `SaveGame`, `.with_saves()`. The game's library exports the result as `pub fn runner(seed: u32) -> Result<Runner<MyGame>, StartError>`, so an adapter needs to know nothing else about the game.
- **Loop.** The adapter calls `Runner::frame(&mut device)` once per display refresh. `Runner::new` refuses a game without `ONE_BIT` or with a tick rate the display cannot follow. The display refreshes 50 or 30 times a second, `Runner::refresh_rate()` says which, and a game runs at that rate, at twice it, or at a whole fraction of it: 100, 50, 25, 10, or 60, 30, 15 and so on.
- **Pacing.** Time is counted in whole microseconds. A frame that comes within an eighth of a tick of its time runs its tick, and the difference is carried, so clock jitter neither skips nor doubles a tick. One frame runs at most two ticks more than its share, and time beyond that is dropped. `Game::tick_scale` is honoured, up to 8.
- **Buttons.** `Buttons` has the four directions, `a`, `b` and `menu`. The directions set the axis of player one, `a` is `ACTION`, `b` is `SECONDARY`, and `menu` is `START`. A press between two ticks reaches one tick even if it was let go. Many handhelds keep their menu button for the system, so a game must not need `START`.
- **Crank.** The device gives an angle. The runner takes the shortest way round from the last one, so a turn of more than half a circle between two refreshes reads as the other way. After docking, undocking or resuming, the first reading only sets the angle. More than one tick can be told is given to the next.
- **Drawing.** Drawn once per frame that ran a tick. The new picture is compared with the last one row by row and only the changed spans are shown. The first frame, and the first after a resume, shows every row, since the system may have drawn over the screen.
- **Suspend and resume.** `Runner::suspend(&mut device)` clears held input and runs one tick with `BACKGROUNDED`, as a phone does, and carries out what that tick saves. The first tick after `Runner::resume` has `RESUMED`, and the time in between is dropped. The adapter also calls `suspend` when the system ends the program.
- **Memory.** The session is unrecorded, so a long game costs nothing for its length, and it stays so after a save is loaded. `Runner::recorded` is the same runner keeping a replay for a bug report while making a game; loading a save ends its recording.
- **Launch context, profile, achievements, scores, purchases, haptics and widgets** are not carried in this version. A game that uses one runs, and the runner logs one line per kind.

### Saves

A game with `SaveGame` keeps using `ctx.save_to`, `load_from` and `delete_save`. The runner handles those events after the tick with `game::save::Saves` over `handheld::FileStore`, which keeps `save-<slot>.json`. A new save is written in full to a `.tmp` file, which then replaces the old one by `rename`, so a power cut leaves the old save or the new one. A leftover `.tmp` is never listed as a slot and is removed when the runner starts. The date in a save comes from `Device::unix_millis`. The slot names, the format and the checks are the engine's own, so a save moves between a computer and a device. The state is copied at the end of the tick that asks, and the document is made while the game plays on: it is written as text, read back, compared and sealed with its checksum, and then goes to its file. A frame works through about 4,096 bytes of it, so a small save is done in the frame that asks and a larger one takes five frames. Until the last of them a power cut leaves the save before. Another save, a load, a delete and `suspend` finish it first. Expect several times the state's size in memory meanwhile. The runner drops the time a load took, and time a save's file takes beyond a refresh, instead of catching up.

### Sound

- The game keeps its `audio.json`, which names an event's sound. `handheld::sound::Bank::new(json, files)` reads the same file with sounds as 8 or 16-bit PCM WAV bytes built into the program.
- It carries `volumes`, `sounds`, `music`, `events` with `sound`, `bus`, `volume`, `looping` and `stop_on`, `music_events` and `stop_events`. It does not carry `falloff`, `pan_by_id` (the sound plays in the centre), fades (they switch at once) or Ogg Vorbis. Each is named once in the bank's report. Captions and streaming settings are ignored. A sound is held in memory with the program, and a minute at 44,100 samples a second and 16 bits is 5 MB, so use short sounds at 11,025 or 22,050 samples a second; the bank reports its size.
- The mixer has 16 voices, whole numbers only, 16-bit stereo at 44,100 samples a second, linear resampling, and stops at full scale instead of wrapping. It runs in `Runner::frame`, never in the device's sound callback.
- Between the two is `handheld::sound::channel(frames)`: a `Feed` the runner fills and a `Tap` the adapter takes from the runner and drains in its callback into two slices of `i16`. It is a ring of atomics, so it holds no lock, never blocks, and is safe whether or not the callback runs on another thread. When the ring runs dry the tap gives silence and counts it.

### The pretend device

`handheld::pretend::Pretend` is a `Device` for tests: scripted buttons and crank, a clock the test moves, files in memory with failures on request, the shown picture put together from the rows it was given, and a log.

## What the device crate has to do

One crate, waiting for the owner's approval of an unsafe crate, the SDK and the Rust target. This list is complete on purpose, so that it stays small:

1. The C event entry point: keep the system's API table on init, create the runner, set the refresh rate, and pass pause, resume, lock, unlock and terminate to `suspend` and `resume`.
2. A global allocator over the system's reallocate call, honouring alignment above what that call promises.
3. A panic handler that logs the message and stops with the system's error screen.
4. The update callback: call `Runner::frame`, and say whether to refresh the display.
5. `Device`: the clock (widening a 32-bit millisecond count, or the high-resolution timer), button state, crank angle and dock, copying the changed rows into the frame buffer and marking them, files, and the log.
6. The sound source callback: `Tap::fill` into its two buffers.
7. The bindings themselves, made from the SDK's own headers when it is installed, never written from memory.

Its author must also measure the stack: parsing a config or a save as JSON recurses, and the stack a device gives the update callback is not stated in its public documents.

## What the packaging plugs into

`build_playdate` implements `builders::Builder` in its own crate and is added to a game's `xtask` with one `.with_by_name(...)` line. What it can rely on:

- A game's library builds with `--no-default-features` for a target without the standard library, and exports `pub fn runner(seed: u32)`, as above.
- The builder writes one request as JSON and runs `package_game` in the project named by `LINTERNA_PLAYDATE_PROJECT`. That project writes the small package that calls the game's `runner`, compiles it for the device and the simulator, checks what the device's loader needs, and hands both to the SDK's packer. All unsafe code and everything of the SDK's stays there.
- The game's name, version and build number are in `builders::GameInfo` and `builders::Release`; other settings go under `[package.metadata.linterna]`.

## Checks

- `cargo check -p <crate> --no-default-features` for `fixed`, `content`, `game`, `render_mono`, `handheld` and the sample. The gate already runs this for every crate with default features, which is why each of them has a default `std` feature.
- `render_mono` and `handheld` are among the crates the gate scans for floating point.
- A replay recorded in the normal build and committed with its hashes, checked by the sample's tests in both builds: `cargo test -p <sample>` and `cargo test -p <sample> --no-default-features`. The gate runs the first. The second is run by hand, and the sample has no dev-dependency that would turn `std` back on.
- Golden one-bit pictures, compared pixel for pixel.
- **None of this proves the device.** Until the Rust target and the SDK are installed, no code has been compiled for the processor, linked, timed or run there. No installed target lacks the standard library, so a forgotten `std` path inside a dependency would show only there.

## Steps

| Step | What |
| --- | --- |
| PD-1 | This contract |
| PD-2 | The gate approves `once_cell` and scans the two new crates for floating point; must merge before the steps that use it |
| PD-3 on | `std` features: `fixed`, `content`, `game` |
| then | `game::one_bit`, `game::crank`, the crank's desktop stand-in |
| then | `render_mono`: frame and tone, fills and shapes, images, meshes and turned sprites, text, budget |
| then | `runtime::one_bit`: headless pictures, captures, the window |
| then | `handheld`: loop and input, pretend device, files and saves, sound |
| last | The sample game (`crates/dropline`) and the guide (`docs/site/platforms/one-bit-handhelds.md`) |
