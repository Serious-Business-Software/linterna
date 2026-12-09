# Linterna render targets, shaders and post-processing contract

## Purpose and scope

Give games an opt-in way to render into offscreen targets, draw with several cameras and viewports, attach their own WGSL to sprites and full-screen passes, and run an ordered post-processing chain, without touching the simulation. Land the engine-owned types, the WGSL ABI, the fixed rules and an executable conformance suite before the production lanes. The plain-language design, alternatives and risks are in [2026-12-07-render-targets-shaders-design.md](2026-12-07-render-targets-shaders-design.md); this document is what the lanes build against.

The contract covers render targets drawn from layer ranges or their own draw lists, targets drawn as sprites, up to four cameras with viewports, a fixed low resolution mode with whole-pixel upscaling, material shaders for sprite-like items, custom and built-in post passes in two stages, the per-frame and per-item uniforms, shader checking with errors that never crash, hot reload in development, capture parity between the window and every headless path, limits and quality tiers for desktop (Metal, Vulkan, DX12), web (WebGPU and WebGL2) and iOS (Metal). Custom vertex shaders, compute, HDR scene textures, feedback targets (reading a previous frame) and MSAA are outside this contract.

## Current path

- [Game](../../../crates/game/src/lib.rs) gives `draw`, `view`, `background` and `ambient`. [DrawList and DrawItem](../../../crates/game/src/draw.rs) carry items with ids, a snap flag and a parallel `Space` per item; sprite-like items have an `i8` layer, shapes are layer 0, and `Light` is a world item. `Rgba`, `Fill` and `StyledText` exist on the F-100 branch (F-104, F-105) and are assumed merged before R-0 starts.
- [build_frame](../../../crates/render/src/frame.rs) sorts items by space, layer and list order into batches of four pipelines; [camera_for_view](../../../crates/render/src/draw_list.rs) makes the camera, keeping a 16:9 box visible; [SpriteRenderer::draw_frame](../../../crates/render/src/pipeline.rs) draws world batches, the [light pass](../../../crates/render/src/light.rs) (an `Rgba16Float` buffer multiplied over the world when ambient is below 255), then screen batches in the 16:9 letterbox. Offscreen targets are `Rgba8UnormSrgb`.
- The window ([runtime gfx](../../../crates/runtime/src/gfx.rs), [runner](../../../crates/runtime/src/game_runner.rs)) keeps `prev` and `curr` draw lists per tick and interpolates by a wall-clock fraction. The [web player](../../../crates/web/src/player.rs) does the same through [web gfx](../../../crates/web/src/gfx.rs), which requests `Limits::downlevel_webgl2_defaults()`. [Capturer](../../../crates/render/src/capture.rs) renders one list at fraction 1 for `game-capture` ([game_cmd](../../../crates/app/src/game_cmd.rs)), F9 [bug reports](../../../crates/runtime/src/bug_report.rs) and the agent ([engine](../../../crates/agent/src/engine.rs)), which calls `capture_clear` and so ignores ambient light.
- [ConfigWatch](../../../crates/runtime/src/config.rs) polls a config file's modification time every 30 frames and restarts the session on a change. Golden render tests compare Metal on this Mac with lavapipe on the Linux gate within 3 per channel ([light_draw](../../../crates/render/tests/light_draw.rs)).

## Contract seam

Plan types live in `game` (a new module `game::render`), with no GPU types, so a game crate needs nothing new. The `render` crate resolves a plan on the CPU (`render::plan`), checks shaders on the CPU (`render::shader`) and draws on the GPU (`render::compose`). `runtime` owns hot reload. The `linterna` facade re-exports the game-side types. Signatures omit derives and bodies; every game-side type is `Clone + Debug + PartialEq`.

### Game side: `game::render`

```rust
struct CameraId(pub u8);
struct TargetId(pub u16);
struct MaterialId(&'static str);              // MaterialId::new("flash"); compared by name
impl MaterialId { const fn new(name: &'static str) -> MaterialId; const fn name(self) -> &'static str; }

enum ShaderKind { Material, Post }
struct ShaderSource { pub name: &'static str, pub kind: ShaderKind, pub wgsl: &'static str }
impl ShaderSource {
    const fn material(name: &'static str, wgsl: &'static str) -> ShaderSource;
    const fn post(name: &'static str, wgsl: &'static str) -> ShaderSource;
}

/// Fractions of the scene, origin top left, y down. Each field is an Fx in 0..=1 (raw 0..=65536).
struct Viewport { pub x: Fx, pub y: Fx, pub w: Fx, pub h: Fx }
impl Viewport {
    const FULL: Viewport; const LEFT_HALF: Viewport; const RIGHT_HALF: Viewport;
    const TOP_HALF: Viewport; const BOTTOM_HALF: Viewport;
    const fn quadrant(index: u8) -> Viewport;  // 0 top left, 1 top right, 2 bottom left, 3 bottom right
    fn pixels(self, size: [u32; 2]) -> Option<[u32; 4]>;  // [x, y, w, h], None when empty (Fixed rule 5)
}

/// Inclusive. LayerRange::ALL is -128..=127. From<RangeInclusive<i8>>.
struct LayerRange { pub min: i8, pub max: i8 }

struct CameraDesc {
    pub view: View,
    pub viewport: Viewport,          // default FULL
    pub layers: LayerRange,          // world items drawn; default ALL
    pub ambient: Option<u8>,         // default Game::ambient
    pub clear: Option<Rgba>,         // default: no clear (the scene's background shows)
    pub post: Vec<PostPass>,         // World stage, inside the viewport
    pub pointer: bool,               // maps the mouse; default: the lowest id
    pub listener: bool,              // places the audio listener; default: the lowest id
}
impl CameraDesc {
    fn new(view: View) -> CameraDesc;
    fn viewport(self, v: Viewport) -> Self; fn layers(self, r: impl Into<LayerRange>) -> Self;
    fn ambient(self, a: u8) -> Self; fn clear(self, c: Rgba) -> Self; fn post(self, p: PostPass) -> Self;
    fn pointer(self) -> Self; fn listener(self) -> Self;
}

enum TargetContent { Layers(LayerRange), List }
enum Filter { Nearest, Linear }
struct TargetDesc {
    pub size: [u16; 2],
    pub view: View,
    pub content: TargetContent,      // default Layers(ALL)
    pub ambient: Option<u8>,
    pub clear: Rgba,                 // default Rgba::new(0, 0, 0, 0)
    pub filter: Filter,              // how a DrawItem::Target samples it; default Nearest
    pub post: Vec<PostPass>,
}
impl TargetDesc {
    fn new(size: [u16; 2], view: View) -> TargetDesc;
    fn layers(self, r: impl Into<LayerRange>) -> Self; fn list(self) -> Self;
    fn ambient(self, a: u8) -> Self; fn clear(self, c: Rgba) -> Self; fn filter(self, f: Filter) -> Self;
    fn post(self, p: PostPass) -> Self;
}

enum Scale { Integer, Fit }
enum HudResolution { Native, Fixed }
enum Resolution { Native, Fixed { size: [u16; 2], scale: Scale, hud: HudResolution } }

enum PostStage { World, Final }
enum TextureRef { Target(TargetId), Sprite { sprite: SpriteId, frame: u16 } }
enum PostPass {
    Bloom { threshold: u8, intensity: Fx, radius: u8 },
    Crt { curvature: Fx, scanlines: u8, mask: u8 },
    Grade { exposure: Fx, contrast: Fx, saturation: Fx, tint: Rgba },
    Lut { lut: SpriteId, frame: u16, strength: u8 },
    Vignette { strength: u8, radius: Fx, color: Rgba },
    Pixelate { cell: u8 },
    Chromatic { offset: Fx },
    Custom { shader: &'static str, params: [[Fx; 4]; 4], textures: [Option<TextureRef>; 2] },
}
enum Quality { Full, Reduced }

/// Rebuilt from empty for every tick by Game::render. Write-only for games.
struct RenderPlan { /* private */ }
impl RenderPlan {
    fn camera(&mut self, id: CameraId, desc: CameraDesc);
    fn target(&mut self, id: TargetId, desc: TargetDesc) -> &mut DrawList;  // the target's own list
    fn post(&mut self, stage: PostStage, pass: PostPass);
    fn material_params(&mut self, material: MaterialId, params: [[Fx; 4]; 4], textures: [Option<TextureRef>; 2]);
    fn resolution(&mut self, resolution: Resolution);
    fn quality(&mut self, quality: Quality);
    fn clear(&mut self);
    fn is_default(&self) -> bool;
    // Read access for the renderer, tools and tests:
    fn cameras(&self) -> &[(CameraId, CameraDesc)];
    fn targets(&self) -> &[(TargetId, TargetDesc, DrawList)];
    fn passes(&self, stage: PostStage) -> &[PostPass];
    fn params(&self, material: MaterialId) -> Option<&([[Fx; 4]; 4], [Option<TextureRef>; 2])>;
    fn resolution_mode(&self) -> Resolution;
    fn quality_override(&self) -> Option<Quality>;
}

struct MaterialUse { pub material: MaterialId, pub params: [Fx; 4] }
impl MaterialUse { const fn new(material: MaterialId, params: [Fx; 4]) -> MaterialUse; }
```

### Draw list and `Game` additions

```rust
enum DrawItem {
    // ... existing variants unchanged ...
    /// A render target drawn like a sprite. `source` is in target pixels (None: all of it).
    Target {
        center: WorldPos, half: Vec2Fx, target: TargetId, source: Option<SourceRect>,
        angle: Angle, flip_x: bool, flip_y: bool, tint: Rgba, layer: i8,
    },
}

impl DrawList {
    fn push_material(&mut self, space: Space, id: u32, snap: bool, item: DrawItem, material: MaterialUse);
    fn material(&self, index: usize) -> Option<MaterialUse>;   // None past the end or for plain items
}

trait Game {
    // ... existing items unchanged ...
    fn render(_state: &Self::State, _plan: &mut RenderPlan) {}
    fn shaders() -> &'static [ShaderSource] { &[] }
}
```

`DrawList::clear` clears materials too. `push` and `push_in` record no material. The agent's `DynSession` gains the same two methods, forwarding to the game.

### WGSL ABI

A game file holds one function and any helpers, consts, structs and aliases it needs. The engine composes **game source, then prelude, then entry points**, so diagnostics carry the game file's own line numbers.

| Kind | Required function | Returns |
| --- | --- | --- |
| Material | `fn material(i: LnMaterialIn) -> vec4<f32>` | linear, premultiplied RGBA; `discard` allowed |
| Post | `fn post(i: LnPostIn) -> vec4<f32>` | linear RGBA for the pass's area |

Prelude declarations a game may use (all others under `ln_` or `Ln` are private):

```wgsl
struct LnFrame {            // 48 bytes, group 0 binding 0 in both kinds
    time: f32,              // seconds of drawn game time, wrapped every 3600 s (Fixed rule 4)
    alpha: f32,             // interpolation fraction, 1 in captures
    tick: u32,
    tick_rate: u32,
    resolution: vec2<f32>,  // pixels of the area being drawn (target, viewport or scene)
    texel: vec2<f32>,       // 1 / resolution
    virtual_px: f32,        // pixels per virtual pixel: output height / 720
    _pad0: f32, _pad1: f32, _pad2: f32,
};
struct LnMaterialIn {
    uv: vec2<f32>,          // 0..1 across the item, y down, after flips
    source_uv: vec2<f32>,   // where the item samples its source
    tint: vec4<f32>,        // linear, premultiplied
    custom: vec4<f32>,      // MaterialUse::params
    frag_px: vec2<f32>,     // pixel centre in the area being drawn
};
struct LnPostIn { uv: vec2<f32>, px: vec2<f32> };  // 0..1 y down, and pixel centre, within the pass's area

var<uniform> ln_frame: LnFrame;
fn ln_param(n: u32) -> vec4<f32>;                  // params[n & 3]
fn ln_extra0(uv: vec2<f32>) -> vec4<f32>;          // texture slot 0, level 0; transparent when unset
fn ln_extra1(uv: vec2<f32>) -> vec4<f32>;
fn ln_sprite(i: LnMaterialIn) -> vec4<f32>;        // material: the item's own colour at source_uv, premultiplied
fn ln_sprite_at(i: LnMaterialIn, source_uv: vec2<f32>) -> vec4<f32>;
fn ln_source(uv: vec2<f32>) -> vec4<f32>;          // post: the input, level 0, clamped to the area
fn ln_source_px(px: vec2<i32>) -> vec4<f32>;       // post: one input texel, clamped to the area
```

Bindings (engine-owned, not declarable by games): group 0 binding 0 `LnFrame`; for materials binding 1 the item's source texture and binding 2 its sampler; group 1 binding 0 the sixteen parameters as `array<vec4<f32>, 4>` (64 bytes), bindings 1 to 4 the two extra textures and samplers; for post passes group 1 binding 5 and 6 the input texture and sampler. Every helper samples with an explicit level 0. The engine's entry points use at most 8 inter-stage locations. The engine compiles each material once per item family (atlas, transformed atlas, target, and fill when present); `ln_sprite` means the right thing in each.

### Render side: `render::plan`, `render::shader`, `render::compose`

```rust
// render::plan (CPU only)
struct DeviceCaps { pub max_texture_side: u32, pub float_render: bool, pub backend: BackendKind }
enum BackendKind { Metal, Vulkan, Dx12, Gl, BrowserWebGpu, Other }
enum PlanWarning {
    CameraDropped(CameraId), TargetDropped(TargetId), PassDropped { stage: String, index: usize },
    TargetClamped { target: TargetId, from: [u16; 2], to: [u16; 2] },
    TargetNotLower { drawn_in: Option<TargetId>, target: TargetId },
    TargetMissing(TargetId), EmptyViewport(CameraId), PoolFull(TargetId),
    MaterialIgnored { material: &'static str, item: &'static str },
}
struct Resolved { /* ordered GPU passes with integer rectangles */ }
impl Resolved { fn describe(&self) -> String; }   // one line per pass, stable text for tests and agents
fn resolve(plan: &RenderPlan, out_size: [u32; 2], caps: &DeviceCaps, quality: Quality) -> (Resolved, Vec<PlanWarning>);
fn default_quality(caps: &DeviceCaps, os: &str) -> Quality;

// render::plan::uniforms (CPU only)
#[repr(C)] struct LnFrame { time: f32, alpha: f32, tick: u32, tick_rate: u32,
    resolution: [f32; 2], texel: [f32; 2], virtual_px: f32, _pad: [f32; 3] }   // 48 bytes, Pod
fn fx_to_f32(v: Fx) -> f32;
fn rgba_linear_premultiplied(c: Rgba) -> [f32; 4];
fn frame_uniforms(tick: u32, tick_rate: u32, alpha: f32, area: [u32; 2], out_height: u32) -> LnFrame;
fn param_block(params: &[[Fx; 4]; 4]) -> [u8; 64];

// render::shader (CPU only)
enum ShaderErrorKind { Rules, Parse, Validate, Portability, Pipeline, Unknown }
struct ShaderError { pub shader: String, pub kind: ShaderErrorKind, pub line: Option<u32>, pub column: Option<u32>, pub message: String }
// Display: "shaders/<shader>.wgsl:<line>:<column>: <kind>: <message>" (line and column left out when None)
struct CheckedShader { pub name: String, pub kind: ShaderKind, pub composed: String }
fn check(kind: ShaderKind, name: &str, wgsl: &str) -> Result<CheckedShader, ShaderError>;
enum ShaderState { Ready, Pending, FellBack(ShaderError) }
struct ShaderSet { /* private */ }
impl ShaderSet {
    fn new(sources: &[ShaderSource]) -> ShaderSet;        // checks every source; never fails
    fn replace(&mut self, name: &str, wgsl: String) -> Result<(), ShaderError>;  // keeps the old one on Err
    fn revert(&mut self, name: &str);                     // back to the embedded source
    fn status(&self) -> Vec<(String, ShaderState)>;       // sorted by name
    fn generation(&self) -> u64;                          // bumps on every successful replace or revert
}

// render::compose (GPU)
struct GameFrame<'a> {
    pub prev: &'a DrawList, pub curr: &'a DrawList,
    pub prev_plan: &'a RenderPlan, pub plan: &'a RenderPlan,
    pub view: View, pub background: Option<Color>, pub ambient: u8,
    pub tick: u32, pub tick_rate: u32, pub alpha: f32,
}
impl<'a> GameFrame<'a> {
    /// A frame at fraction 1 with prev = curr, as every capture uses.
    fn still(list: &'a DrawList, plan: &'a RenderPlan, view: View, background: Option<Color>,
             ambient: u8, tick: u32, tick_rate: u32) -> GameFrame<'a>;
}
struct FrameReport { pub legacy_path: bool, pub warnings: Vec<PlanWarning>, pub fallbacks: Vec<String> }
struct Composer { /* private */ }
impl Composer {
    fn new(gpu: &Gpu, output_format: wgpu::TextureFormat, shaders: &[ShaderSource], quality: Option<Quality>) -> Composer;
    fn draw(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, output: &wgpu::TextureView,
            size: [u32; 2], frame: &GameFrame) -> FrameReport;
    fn shaders_mut(&mut self) -> &mut ShaderSet;
    fn status(&self) -> Vec<(String, ShaderState)>;
    fn quality(&self) -> Quality;
}

// render::capture additions
impl Capturer {
    fn with_shaders(shaders: &[ShaderSource], quality: Option<Quality>) -> anyhow::Result<Capturer>;
    fn capture_frame(&mut self, frame: &GameFrame, size: [u32; 2]) -> anyhow::Result<(RgbaImage, FrameReport)>;
}
fn describe_plan(plan: &RenderPlan, report: &FrameReport) -> String;
```

Existing `SpriteRenderer`, `Capturer::capture*`, `render_frame_offscreen` and `Gfx::present_frame` keep their signatures and behavior; the cutover moves callers to `Composer`, not the old functions.

### Runtime and facade

```rust
// runtime::shader_watch (not on wasm32 or iOS)
enum ShaderEvent { Replaced(String), Rejected(ShaderError), Reverted(String) }
struct ShaderWatch { /* private */ }
impl ShaderWatch {
    fn new(dir: PathBuf, sources: &[ShaderSource]) -> ShaderWatch;
    fn poll(&mut self, shaders: &mut ShaderSet) -> Vec<ShaderEvent>;   // reads <dir>/<name>.wgsl for each source
}

// linterna
impl<G: Game> Play<G> {
    fn shader_dir(self, path: impl Into<PathBuf>) -> Self;
    fn quality(self, quality: Quality) -> Self;
}
// linterna::prelude adds: RenderPlan, CameraDesc, CameraId, Viewport, TargetDesc, TargetId,
// PostPass, PostStage, MaterialId, MaterialUse, ShaderSource. Everything else is linterna::game::render.
```

## Fixed rules

1. **Boundary.** The runner calls `G::render(state, plan)` on a cleared plan right after `G::draw` for each tick, and keeps `prev_plan` and `plan` exactly as it keeps `prev` and `curr`. Captures gather from the current state. `Session`, hashing, replay recording and verification, seeking and `tick` never call `render`, and no API hands renderer or GPU data back to game code. Shader readiness, warnings and hot reload change pixels only.
2. **Legacy equivalence.** When `plan.is_default()`, no list item has a material and no item is `DrawItem::Target`, `Composer::draw` takes the legacy path: the same `SpriteRenderer::draw_frame` calls as today on the output view, with `FrameReport::legacy_path` set. A game with neither new method draws byte-identical pixels to the parent commit on the same adapter.
3. **Numbers.** `fx_to_f32(v) = ((v.raw() as f64) / 65536.0) as f32`. A `u8` strength is `n / 255`. `rgba_linear_premultiplied` applies the sRGB transfer function in `f64` and multiplies by `a / 255` before narrowing. Uniform blocks are little-endian with the layouts above. These are CPU computations with exact expected bytes.
4. **Time.** `drawn = max(0, tick - 1 + alpha)` in `f64`; `time = (drawn mod (tick_rate * 3600)) / tick_rate`, narrowed to `f32`. Captures use `alpha = 1`, so `time = (tick mod (tick_rate * 3600)) / tick_rate`. The window's `alpha` is the runner's interpolation fraction. Nothing reads the wall clock.
5. **Viewports.** For a side of `n` pixels, `edge(f) = floor(clamp(f.raw, 0, 65536) * n / 65536)` in `u64`. A viewport's pixels are `[edge(x), edge(y), edge(min(x + w, 1)) - edge(x), edge(min(y + h, 1)) - edge(y)]`, so neighbours share edges with no gap or overlap. An empty rectangle skips the camera with `EmptyViewport`. Each camera projects with `camera_for_view(view, w / h)` of its own rectangle.
6. **Order.** Targets render in ascending `TargetId`, then cameras in ascending `CameraId` (later over earlier), then the main World stage, screen items, the Final stage, the upscale for `Resolution::Fixed`, and the copy to the output. Passes run in insertion order. A repeated `camera` or `target` id replaces the earlier entry in place.
7. **Targets.** `Layers(r)` draws `curr` world items whose layer is in `r`, with lights culled to the target's view and its ambient (default `Game::ambient`). `List` draws the target's own list: world items through the target's view, screen items one unit per target pixel from the top left; its previous list comes from `prev_plan` for interpolation. Each target is cleared to `clear` every frame and keeps nothing between frames. Inside a target, a `DrawItem::Target` may name only a lower id; any other reference draws nothing and warns `TargetNotLower`. Cameras and screen items may name any declared target; an undeclared one draws nothing and warns `TargetMissing`. A drawn target samples premultiplied with its `filter`; `source` is clamped to the target; `tint` multiplies.
8. **Cameras.** A plan without cameras has one implicit camera: `Game::view`, `Viewport::FULL`, all layers, `Game::ambient`. Declared cameras replace it. Screen items draw once, after all cameras, in the 16:9 letterbox of the scene. The pointer and listener camera is the lowest id with the flag set, else the lowest id. Mouse world positions map through that camera's rectangle and, in `Resolution::Fixed`, through the inverse upscale.
9. **Fixed resolution.** The scene is a texture of `size`. `Integer` scales by `k = max(1, min(floor(W / w), floor(H / h)))`, centred with whole-pixel offsets; `Fit` scales by the largest factor that fits, with the rectangle's edges by rule 5. Sampling is nearest. Bars take the background colour. `HudResolution::Native` draws screen items after the upscale in the output's letterbox; `Fixed` draws them into the scene before it.
10. **Materials.** A material applies to `Sprite`, `SpriteRect`, `SpriteEx`, `Target` and (when present) `Fill`. On any other item it is ignored with `MaterialIgnored`. Batches split where the material or its parameters change; draw order (space, layer, list order) is unchanged. A missing or failed material draws the item with the plain shader, or, while a `ShaderWatch` is active, with the engine's error material (open question 1 in the design).
11. **Post.** Camera passes run after that camera's lighting, scissored to its rectangle. The World stage runs over the scene after all cameras and before screen items. The Final stage runs after screen items. Target passes run inside the target. Each pass reads the previous result and writes the other of two ping-pong textures. Built-in parameters are clamped to documented ranges. Sizes are in virtual pixels (`virtual_px`). A failed or unknown custom pass is the identity.
12. **Shaders.** `check` applies, in order: the rules (no `@group`, `@binding`, `@vertex`, `@fragment`, `@compute`, `@workgroup_size`, `override`, `var<workgroup>` or `enable`; no declaration named `ln_*` or `Ln*`; no use of private prelude items; the required function with the exact signature; at most 64 KiB), naga parsing and validation with `Capabilities::empty()`, translation to GLSL ES 3.00 (`is_webgl`), MSL 2.1 and SPIR-V 1.0, and the deny list: `textureGather`, `textureGatherCompare`, `textureNumLevels`, `textureNumLayers`, `textureNumSamples`, `countOneBits`, `countLeadingZeros`, `countTrailingZeros`, `reverseBits`, `extractBits`, `insertBits`, `firstLeadingBit`, `firstTrailingBit`, `pack4x8snorm`, `pack4x8unorm`, `unpack4x8snorm`, `unpack4x8unorm`, `dot4U8Packed`, `dot4I8Packed` and any subgroup or atomic built-in. Pipelines are created inside `push_error_scope(Validation)` and `pop_error_scope`; on native the scope is awaited at once, on the web it resolves later and the shader stays `Pending` (drawn with the fallback) until then. `Composer::new` creates every registered shader's pipelines up front.
13. **Limits.** Cameras 4; targets 8; target side `min(caps.max_texture_side, 4096)`, and 2048 on `Reduced`; target pool 64 MiB (32 MiB on web and iOS) counted at 4 bytes per pixel; passes 8 per main stage, 4 per camera and 4 per target; 64 registered shaders; 32 distinct materials in one frame; 16 parameters per material or pass, 4 per item, 2 extra textures. Over a limit, the highest ids and the last passes are dropped first, each with one warning. An oversize target is clamped per side, keeping its whole view. Warnings print once per `(warning, id)` for the life of a `Composer`.
14. **Capture parity.** The window, the web player, `game-capture`, F9 bug reports and the agent all build a `GameFrame` and draw through a `Composer`. A non-legacy frame renders into `Rgba8UnormSrgb` textures, and only the final copy differs (surface view or readback). On the same adapter, size and frame, the readback equals the bytes the surface path writes, after channel order.
15. **Hot reload.** Only `ShaderWatch` changes a `ShaderSet` after creation. A changed file that passes `check` replaces the shader between frames; one that fails keeps the previous version and yields `Rejected`; a deleted file reverts to the embedded source. The session is never restarted or touched.
16. **Quality.** Chosen once when a `Composer` is made: the plan's or `Play`'s override, else `Full` on desktop and browser WebGPU, `Reduced` on WebGL2 and iOS. `Reduced` changes only bloom (quarter resolution, three levels instead of five) and the target side cap. Frame timing never changes it. Headless captures default to `Full`; bug reports use the window's tier.

## Error behavior

| Situation | Result | Report |
| --- | --- | --- |
| Rules, parse, validation or portability failure at startup | Shader `FellBack`; material items draw plainly, custom passes are skipped | Once to stderr (console on web) as `shaders/<name>.wgsl:L:C: kind: message`; in `status()`, `FrameReport::fallbacks`, `describe_plan` |
| Same, on hot reload | Previous version keeps running | `ShaderEvent::Rejected`, printed once per change |
| Driver or browser compile error at pipeline creation | As a startup failure, from the error scope; never a panic | As above with kind `Pipeline` |
| Unknown material or post shader name | Plain draw or identity pass | Once, kind `Unknown` |
| Target missing, not lower, over a limit, oversize, empty viewport | Per rules 7, 5 and 13 | `PlanWarning`, once |
| Material on an unsupported item | Item draws plainly | `MaterialIgnored`, once |
| Device lost, surface lost | Existing runner behavior | Existing messages |

No path panics on game-provided shader text or plan values. `Composer::draw` returns a report and never an error; only GPU device failure is an error, as today.

## Integration and compatibility

- Additive everywhere: existing games, tests, replays, saves and agent JSON stay valid. `DrawItem::Target` is a new variant; every match on `DrawItem` outside `game` and `render` in this repository already has a wildcard arm. The release that ships it is a minor version bump unless the owner rules otherwise (design, open question 2).
- Freeze every existing render golden and add a legacy-equivalence fixture at R-0 that captures each registered game at a fixed tick through the parent's `Capturer::capture_with_ambient` and through `Capturer::capture_frame`, byte for byte on the same adapter.
- The agent's capture moves to `capture_frame`, which includes ambient light (today it is left out). Its description gains `describe_plan` as a suffix only when the plan is not default, so existing descriptions are unchanged.
- The web build requests `Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())` and reads `DeviceCaps::float_render` from the adapter's format features for `Rgba16Float`; when it is false, the light buffer and bloom use `Rgba8Unorm`.
- Input: the pointer camera replaces `camera_for_view(Game::view)` in `LiveInput::sample` only when the plan declares cameras or a fixed resolution. Audio: the listener camera replaces the main camera in the same case.
- Determinism checks: the gate's safe list covers `crates/render`, `crates/game` and `crates/app`; changes in `runtime`, `agent` and `linterna` run the determinism check as usual.

## Comparison classes

- **Exact:** byte-identical. Required for the same adapter and inputs: repeated captures, capture against window path, legacy equivalence, whole-pixel upscale blocks, and CPU outputs (resolved plans, uniform bytes, shader diagnostics).
- **Near:** every channel within 3. Required across adapters (Metal on this Mac, lavapipe on the Linux gate) for passes without heavy filtering, matching the existing goldens.
- **Filtered:** at least 99% of pixels within 4 per channel, every pixel within 16, mean absolute error at most 1.0 per channel. For bloom, CRT curvature and chromatic aberration across adapters, and for comparisons against CPU reference implementations.

## Conformance gate

Classes: **CPU** needs no adapter and runs everywhere, including the cloud gate. **SW** needs a GPU adapter and runs headless on the cloud Linux gate through lavapipe (and locally on Metal); goldens are checked in and compared by the class named. **Local** needs real hardware or a browser and runs on this Mac only, headless (no windows), until a gate lane exists for it. Each test lands in a new file in the step named, red first, and is frozen from then on.

| # | Test | Asserts | Class | Lands with |
| --- | --- | --- | --- | --- |
| 1 | `default_plan_draws_the_legacy_pixels` | Every existing golden unchanged; each registered game's capture through `capture_frame` equals the legacy path byte for byte; `legacy_path` set | SW, Exact | R-0 |
| 2 | `render_never_touches_the_simulation` | Per-tick hashes, events and replay JSON identical with `render` called every tick, never, and with every shader failing; seek and verify unchanged | CPU | R-0 |
| 3 | `plan_values_pack_to_exact_bytes` | `fx_to_f32` at edges (0, 1 raw, 256.0, max), `rgba_linear_premultiplied`, `LnFrame` and parameter bytes, time wrap at `tick_rate * 3600`, `alpha` handling | CPU, Exact | R-0 |
| 4 | `viewports_tile_without_gaps_or_overlap` | Halves, thirds and quadrants at odd sizes (1279 by 719, 1 by 1) cover every pixel once; clamping; empty viewport warning | CPU, Exact | R-0 |
| 5 | `cameras_project_through_their_own_aspect` | `camera_for_view` per rectangle; the 16:9 box stays visible; implicit camera equals today's | CPU, Exact | R-0 |
| 6 | `targets_render_in_id_order_and_never_cycle` | Ascending order; self, higher and missing references draw nothing with one warning; cameras may name any target | CPU, Exact | R-0 |
| 7 | `limits_drop_in_a_fixed_order` | Fifth camera, ninth target, ninth pass, pool overflow, oversize clamp, Reduced cap; same warnings in the same order; each printed once | CPU, Exact | R-0 |
| 8 | `layer_ranges_and_spaces_select_items` | Layer filters, shapes as layer 0, lights culled per view, screen items once after cameras, `List` content and its interpolation pairing | CPU, Exact | R-0 |
| 9 | `resolved_plans_describe_stably` | `Resolved::describe` and `describe_plan` text for a fixed set of plans | CPU, Exact | R-0 |
| 10 | `shader_errors_name_the_file_line_and_column` | Parse, type, validation and portability errors report the game file's own line and column; Display format | CPU, Exact | R-1 |
| 11 | `shader_rules_reject_bindings_entry_points_and_reserved_names` | Each forbidden construct, private prelude use, missing or mistyped `material` or `post`, 64 KiB limit | CPU | R-1 |
| 12 | `portable_profile_rejects_what_webgl2_cannot_run` | `f16`, storage buffers, every deny-list built-in rejected as `Portability`; loops, const arrays, structs, derivatives, math built-ins and every public helper accepted and translated to GLSL ES 3.00, MSL and SPIR-V | CPU | R-1 |
| 13 | `engine_shaders_pass_the_portable_profile` | Every prelude, entry point and built-in pass passes `check` and all three translations | CPU | R-1, extended by R-4 in a new file |
| 14 | `shader_set_replaces_keeps_and_reverts` | `replace` success bumps `generation`; failure keeps the previous text and state; `revert`; sorted `status` | CPU | R-1 |
| 15 | `capture_equals_the_window_path` | A frame with targets, cameras, materials and both stages drawn to a `Bgra8UnormSrgb` texture through the surface copy equals the readback after swizzle; `game-capture`, bug reports and the agent route through `capture_frame`; agent captures now include ambient | SW, Exact | R-2 |
| 16 | `captures_repeat_exactly` | Two captures of one state, and captures after the pool reuses textures, are identical; targets keep nothing between frames | SW, Exact | R-2 |
| 17 | `a_target_drawn_one_to_one_matches_a_direct_draw` | A scene rendered into a target and drawn at 1:1 with `Nearest` matches drawing it straight into that rectangle; `source`, flips, angle and tint | SW, Near | R-2 |
| 18 | `split_screen_draws_each_camera_in_its_viewport` | Two and four cameras: pixels outside a rectangle untouched by that camera, HUD over all, per-camera clear; golden | SW, Near | R-2 |
| 19 | `picture_in_picture_and_mirror` | A small camera over the main one; a mirror target drawn with `flip_y`; golden | SW, Near | R-2 |
| 20 | `fixed_resolution_upscales_by_whole_pixels` | 320 by 180 into 1280 by 720 and 1366 by 768: every scene texel is an exact `k` by `k` block, bars in the background colour, both HUD modes, mouse inverse mapping | SW, Exact | R-2 |
| 21 | `lights_apply_per_camera_and_target` | Lights culled per view, ambient overrides, screen items unlit, against the falloff formula used by `light_draw` | SW, Near | R-2 |
| 22 | `material_inputs_reach_the_shader` | A material that writes `custom`, `ln_param`, `time`, `tick` and `uv` as colours: pixels equal the expected quantized values within 1; the same tick gives the same pixels | SW | R-3 |
| 23 | `materials_keep_draw_order_and_batches` | Interleaved materials and plain sprites across layers draw in the same order as without materials | SW, Near | R-3 |
| 24 | `bad_material_falls_back_to_the_plain_sprite` | A rules failure, a parse failure and a forced pipeline error (a test hook inside the error scope) draw exactly the plain pixels, with no panic and one report each; the error material appears only with a watch active | SW, Exact | R-3 |
| 25 | `unknown_names_and_ignored_materials_report_once` | Unknown material or pass, material on a `Rect` or `Text`: plain or identity output, one warning | SW, Exact | R-3 |
| 26 | `post_stages_keep_their_order` | World stage leaves the HUD untouched and Final processes it; two passes in either order give the two expected different results; camera and target chains stay in their rectangles | SW, Near | R-4 |
| 27 | `bad_post_pass_is_the_identity` | A chain with a failing custom pass equals the chain without it | SW, Exact | R-4 |
| 28 | `builtin_passes_match_their_cpu_references` | Vignette, pixelate, grade and LUT against CPU references on a 64 by 36 image (Near); bloom, CRT and chromatic aberration (Filtered); one golden each at 320 by 180 | SW | R-4, one file per built-in |
| 29 | `virtual_pixel_sizes_follow_the_output_height` | Pixelate, scanlines and chromatic offset at 640 by 360 match 1280 by 720 after a box downscale | SW, Filtered | R-4 |
| 30 | `quality_tiers_change_only_bloom_and_caps` | Defaults per backend and OS; `Reduced` changes bloom levels and resolution and the target cap and nothing else | CPU, Exact, and SW, Near | R-5 |
| 31 | `web_requests_texture_sizes_the_adapter_allows` | The web limits request keeps the WebGL2 defaults but takes the adapter's texture size; `float_render` false selects `Rgba8Unorm` for lights and bloom | CPU | R-5 |
| 32 | `hot_reload_swaps_or_keeps_the_last_good_shader` | `ShaderWatch` on a temporary folder: a valid edit replaces, an invalid edit is rejected and the old shader still draws, a deletion reverts; the session's tick and hash are unchanged | CPU, then SW for the draw | R-6 |
| 33 | `existing_games_build_and_pass_unchanged` | Starter, samples, Wickwood, Survival and Pong build and pass with no source change; the new prelude names do not collide | CPU | R-0, rerun by every lane |
| 34 | `metal_matches_the_goldens` | Every SW golden within its class on this Mac's Metal adapter | Local | R-2 onward |
| 35 | `webgl2_runs_every_engine_shader` | The web build in headless Chrome with WebGPU disabled: every built-in and a custom material and pass reach `Ready` (no fallback in the console), and a capture is Filtered against the lavapipe golden | Local | R-5 |
| 36 | `gles_backend_compiles_the_portable_set` | wgpu's GL backend on llvmpipe through EGL with `Gles3MinorVersion::Version0`: the accepted fixtures and every engine shader create pipelines; the first step records whether the context really compiles as ES 3.00 | SW on the gate only if the image change is approved (design, open question 3); otherwise Local on Linux | R-5 |
| 37 | `frame_budget_benchmark` | Headless benchmark of plan resolution and each pass at 1920 by 1080 (Metal) and 1280 by 720 (WebGL2); reports, then budgets frozen as limits | Local, report only until frozen | R-5 |

## Build lanes and landing order

Steps keep the 300-line limit on non-test Rust and WGSL. Built-in WGSL counts against it, so each built-in pass is its own step. Every behavior starts with a new test file seen red. The reviewer approves the `naga` dependency on the gate base first.

| Lane | Commit slices, in order | Steps | Can start after |
| --- | --- | --- | --- |
| R-0 Contract and harness | `game::render` types, `DrawItem::Target` (drawn as nothing yet) and `push_material`; `Game` and `DynSession` defaults and plan gathering in the runners; `render::plan` resolver and warnings; uniform packing; comparison helpers (Exact, Near, Filtered) and CPU reference images for tests; legacy-equivalence fixtures. Tests 1 to 9 and 33. | 6 | Owner sign-off on this contract |
| Gate approval | `naga` 30.0.2 with `wgsl-in` and `glsl-out` added to the approved list | 1 | Owner sign-off |
| R-1 Shader front end (CPU) | Rules check; composition, parse and validate with game-file positions; translations and the deny list; `ShaderSet` and status; the final prelude helpers. Tests 10 to 14. | 5 | R-0 types, gate approval |
| R-2 Composer, targets and cameras (GPU) | `Composer` with the intermediate scene texture, final copy and legacy short-circuit; cutover of `game-capture`, bug reports, agent, window and web to `GameFrame`; target pool and `Layers` content; `DrawItem::Target` drawing; `List` content with interpolation; cameras, viewports and per-camera lighting; fixed resolution and pointer mapping; limits and `describe_plan`. Tests 15 to 21. | 8 | R-0 |
| R-3 Materials (GPU) | Per-item parameters in instances and the material batch key; atlas family pipelines from `ShaderSet`; transformed atlas, target and fill families; error scopes, fallback, error material and prewarm; plan parameters and extra textures. Tests 22 to 25. | 5 | R-1; R-2's composer step (target family after R-2's target step) |
| R-4 Post chain and built-ins (GPU) | Chain executor (ping-pong, stages, scissor) and custom passes; vignette and pixelate; chromatic aberration; grade and LUT; CRT; bloom in two steps. Tests 26 to 29. | 7 | R-0; built-in shaders can be written and pass test 13 as soon as R-1 lands; wiring needs R-2's composer step |
| R-5 Platforms and limits | Web limits and float-format fallback; async error scopes and browser compilation info on the web; device caps and quality tiers on iOS and desktop; the GL backend lane (if approved); headless benchmark and frozen budgets. Tests 30, 31, 35 to 37. | 5 | R-2, R-3, R-4 |
| R-6 Facade, hot reload, guide and sample | Facade re-exports, `Play::shader_dir` and `quality`; `ShaderWatch` and runner wiring; a guide section; a sample game with split screen, a minimap target, a hit-flash material and a CRT finish. Test 32. | 4 | R-1 for the watch; R-2 to R-4 for the sample |

About 41 steps. After R-0 and the approval, R-1, R-2 and the R-4 built-in shaders proceed in parallel; R-3 joins when R-1 and R-2's first step are in; R-5 and R-6 close it out. R-2 is the critical path (8 steps), so it starts first and gets the strongest implementer. Survival's minimap and a Wickwood CRT toggle are good first adopters after R-6 but are game work, not part of this contract.

## Rust dependencies

- `naga` 30.0.2 as a direct dependency of `render` with `wgsl-in` and `glsl-out`, for checks and the GLSL ES translation on every platform; `msl-out` and `spv-out` only as a dev-dependency feature for the translation tests. It is already in the lock file through wgpu, and the web build already links `wgsl-in` and `glsl-out` through wgpu's WebGL path, so the wasm size change should be near zero; desktop gains the GLSL writer. Measure both in R-1. `wgpu::naga` is not used for this because its features follow wgpu's backends.
- No file-watching crate: `ShaderWatch` polls modification times like `ConfigWatch`.
- No render graph, image-processing or shader-preprocessor crates.

## Decisions

Approved by the owner on 2026-12-07, with the recommended answer to each of the five design questions: the magenta error material while a `ShaderWatch` is active; `DrawItem::Target` ships as a minor version bump; EGL and llvmpipe join the Modal gate image so the GL backend lane runs in the gate (it lands first, followed by one remote canary); WebGL2 and iOS default to the Reduced tier and frame time never switches tiers; hot reload is on whenever `shader_dir` is set and exists, like `config_file`.

### Clarifications

Recorded on 2026-12-07 during R-1, as rulings on the questions the lanes raised.

1. **Portability in the rules pass.** The rules pass finds `f16` (the type, its vector and matrix aliases and `h` literals) and `var<storage>` and reports them as `Portability` with their positions, because naga would otherwise refuse them as parse or validation errors (test 12). The same pass names atomics (the `atomic` type and `atomic*` built-ins) and subgroup built-ins (`subgroup*`, `quadBroadcast*`, `quadSwap*`) as `Portability`, since naga refuses subgroups only by capability and accepts an uncalled helper that uses atomics.
2. **Translations.** `check` translates to GLSL ES 3.00 only. MSL 2.1 and SPIR-V 1.0 translation happens in the conformance tests, with `msl-out` and `spv-out` as dev-only features.
3. **Deny-list order.** The deny-list scan runs after validation and before the GLSL ES translation, so its errors carry positions; it covers every function, called or not. Translation stays the last stage, and its errors have no position.
4. **Additions to the seam.** `render::shader::compose`, `ShaderSet::shader`, `MAX_SHADERS` and `MAX_SOURCE_BYTES`. In `ShaderSet::new` a repeated name replaces the earlier source in place, and every source past the 64th distinct name falls back with a `Rules` error and cannot be replaced.
5. **Post pass areas.** A camera's post chain runs on a texture the size of the camera's rectangle: the composer copies the rectangle into it, runs the chain there and writes the result back scissored. So for every post pass `ln_source(uv)` addresses the whole input texture, `ln_source_px` loads its texels, both clamped to its edge texels, and `LnPostIn` and `ln_frame.resolution` describe the pass's own area. Bloom's internal steps read inputs of another size than their output. Post input and extra textures are sampled linearly with clamp-to-edge, and the extra slots also take the engine's internal textures.
6. **Positions.** Lines count `\n` and columns count bytes from 1, as naga does.
