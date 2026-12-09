# Render targets, custom shaders and post-processing: design

Task F-200. Design only; the contract is [2026-12-07-render-targets-shaders-contract.md](2026-12-07-render-targets-shaders-contract.md).

## What games get

Today a game describes one picture: `Game::draw` fills a `DrawList`, `Game::view` says where the one camera looks, and `background` and `ambient` set the clear colour and the light level. The renderer draws world items through that camera, multiplies them by the light buffer when the ambient level is below 255, then draws screen items in a 16:9 letterbox. Every pixel comes from a fixed set of built-in shaders.

This design adds four things, all opt-in:

1. **Render targets.** A game can render the world (all of it, a range of layers, or a separate draw list) through its own camera into an offscreen texture of a chosen size, then draw that texture as a sprite. That covers minimaps, picture-in-picture, mirrors and portals.
2. **Cameras and viewports.** A game can replace the single camera with up to four, each with a rectangle of the window. That covers split screen. A fixed low resolution mode renders the whole game into a small texture and scales it up by whole pixels, for crisp pixel art at any window size.
3. **Custom shaders.** A game can write WGSL for a sprite material (a hit flash, a dissolve, a water ripple, an outline) or for a full-screen post pass. It writes one function against a small engine prelude; the engine owns the vertex stage, the bindings and the entry points.
4. **A post-processing chain.** An ordered list of passes over the world (after lighting) or over the finished frame (after the HUD), with built-ins for bloom, CRT and scanlines, colour grading, LUTs, vignette, pixelate and chromatic aberration, plus custom passes.

A game that does nothing new draws exactly the same pixels as before, through the same code path.

## How a game uses it

Two default methods are added to `Game`, so existing games compile and behave unchanged:

```rust
fn render(_state: &Self::State, _plan: &mut RenderPlan) {}
fn shaders() -> &'static [ShaderSource] { &[] }
```

`render` reads the state and writes a `RenderPlan`: plain data in the `game` crate (no GPU types) that lists cameras, render targets, post passes and material parameters, using fixed-point numbers like the rest of the game API. `shaders` names the game's WGSL files, embedded at build time with `include_str!`, the way `Sounds` embeds audio. Because both live on the trait, every path that draws a game (the window, the web player, `linterna game-capture`, F9 bug reports and the agent's `capture` tool) sees the same plan and the same shaders with no extra wiring.

A two-player game with a minimap and a CRT finish:

```rust
const SHADERS: &[ShaderSource] = &[
    ShaderSource::material("flash", include_str!("../shaders/flash.wgsl")),
];
const FLASH: MaterialId = MaterialId::new("flash");

fn render(state: &State, plan: &mut RenderPlan) {
    plan.camera(CameraId(0), CameraDesc::new(state.view_of(0)).viewport(Viewport::LEFT_HALF));
    plan.camera(CameraId(1), CameraDesc::new(state.view_of(1)).viewport(Viewport::RIGHT_HALF));
    plan.target(TargetId(1), TargetDesc::new([192, 192], state.map_view()).layers(-8..=0));
    plan.post(PostStage::Final, PostPass::Crt { curvature: Fx::ratio(1, 10), scanlines: 96, mask: 64 });
}

fn draw(state: &State, out: &mut DrawList) {
    // ... the world as before, then the minimap in the HUD:
    out.push_in(Space::Screen, 900, false, minimap_item(TargetId(1))); // a DrawItem::Target

    // a sprite that flashes white when hit:
    out.push_material(Space::World, 12, false, enemy_sprite, MaterialUse::new(FLASH, [state.flash(12), Fx::ZERO, Fx::ZERO, Fx::ZERO]));
}
```

The material file is one function:

```wgsl
fn material(i: LnMaterialIn) -> vec4<f32> {
    let c = ln_sprite(i);
    return vec4(mix(c.rgb, vec3(c.a), i.custom.x), c.a) * i.tint;
}
```

## The determinism boundary

Rendering is outside the simulation. Floats are fine there, and nothing there may feed back into `tick`:

- `render` takes `&State` and writes the plan; no API returns anything from the GPU or the renderer to game code. `Session::step`, hashing, replays and seeking never call `render`.
- Every value a shader reads from the game arrives through the plan as an integer or an `Fx`, converted to `f32` by one fixed rule. The shader time uniform comes from the tick count and the interpolation fraction, never from the wall clock.
- Captures are taken at an interpolation fraction of exactly 1, so a capture is a pure function of the state, the tick, the requested size and the adapter. The window interpolates by wall-clock time between ticks, as it already does, so individual window frames are not reproducible; captures are.
- Hot-reloading a shader changes pixels only. It never restarts or touches the session (unlike a config reload, which must restart because config shapes the simulation).
- Render targets cannot read the previous frame (no feedback buffers in this version), so a capture of one state can always reproduce what the window showed at that tick.

Tests compare captures in three classes. **Exact** means byte-identical, which holds for the same adapter and the same inputs (repeated captures, the capture path against the window path, a game with no plan against the legacy renderer). **Near** means within 3 per channel everywhere, the rule today's goldens use between Metal on this Mac and lavapipe on the Linux gate. **Filtered** is for passes with many taps or transcendental functions (bloom, CRT curvature, chromatic aberration): at least 99% of pixels within 4, every pixel within 16, mean error at most 1 per channel. Pixels never enter a state hash.

## Rendering order

For each frame the renderer resolves the plan into an ordered list of GPU passes:

1. Render targets, in ascending `TargetId`. A target may draw (as a sprite) only targets with a lower id, so the order is fixed and cycles are impossible by construction. Each target renders its content through its camera, applies the world lighting for that camera, then its own post passes.
2. Each camera, in ascending `CameraId`, into its viewport of the scene texture: world items in its layer range, the light pass for its view, then its own World-stage post passes. Later cameras draw over earlier ones, which is how picture-in-picture works.
3. The main World-stage chain over the whole scene.
4. Screen items (the HUD) in the 16:9 letterbox, as today.
5. The Final-stage chain over everything.
6. In the fixed low resolution mode, an upscale by the largest whole number that fits, centred, with the background colour in the bars. The HUD can be drawn after the upscale at native resolution (crisp text) or before it at the low resolution.
7. A copy into the window surface, or a readback for a capture.

When the plan is empty and no item uses a material or a target, the renderer skips all of this and draws straight to the surface exactly as it does now. That keeps legacy pixels byte-identical and costs nothing for games that do not opt in.

### Lighting

The light pass in [light.rs](../../../crates/render/src/light.rs) stays a fixed engine stage. It runs once per camera and per target, culling lights by that view, with the game's ambient level or a per-camera override, scissored to the viewport. Post passes on the World stage run after it, so bloom picks up bright lit areas. The scene stays in 8-bit sRGB as today, so a light still caps at full daylight and bloom works from a brightness threshold rather than from values above 1.

## Custom shaders

### Why one function and not a whole module

| Option | For | Against |
| --- | --- | --- |
| A. Games write whole WGSL modules with their own entry points and bindings | Full freedom | Games depend on the engine's instance layout and binding numbers, which have already changed (the transformed sprite packing). Validation has to understand arbitrary layouts. WebGL2 portability is the game's problem. |
| B. Games write one function (`material` or `post`) against an engine prelude (recommended) | The engine owns vertex layout, bindings and entry points, so it can change them freely. A small, documented surface. Errors can be checked against fixed rules. | Less freedom: no custom vertex shaders, no extra buffers. |
| C. Built-in effects only, with parameters | Safest | Does not meet the goal of game-written shaders. |

Recommend B, the approach Godot's canvas shaders and Bevy's material functions take, in plain WGSL. The engine builds each module as the game's source first, then the prelude, then the engine's entry points. WGSL allows declarations in any order, so this works, and it means error line numbers in the composed module are the line numbers in the game's file, with no remapping. (Checked with naga 30.0.2: a type error on line 2 of a game file is reported at `2:9`.)

Games may not declare bindings, entry points or `enable` directives, and names starting `ln_` or `Ln` belong to the prelude. They read the engine's data only through documented helpers (`ln_sprite`, `ln_source`, `ln_extra0`, `ln_param`, `ln_frame`), and every helper samples with an explicit level of 0. That makes the browser's stricter uniformity rules irrelevant to texture sampling, and atlas pages and targets have no mipmaps anyway.

### Uniforms

Three kinds of game data reach a shader, all from the plan or the draw list:

- **Frame uniforms** (engine-filled): the drawn time in seconds, the interpolation fraction, the tick and tick rate, the target size and texel size, and target pixels per virtual pixel. Time wraps every hour of game time to keep `f32` precise; shaders that need a longer period use the tick.
- **Material or pass parameters**: sixteen numbers (four `vec4`) per material per frame or per post pass, set in the plan.
- **Per-item parameters**: four numbers per drawn item, carried in the instance data, for things like a per-enemy flash amount.

Up to two extra textures per material or pass, each an atlas sprite frame (a noise texture, a LUT) or a render target.

Sizes in built-in passes are in virtual pixels (1/720 of the drawable height, matching `SCREEN_SIZE`), so a 1280 by 720 capture and a 2560 by 1440 window look the same.

### Validation and errors

A bad shader must never crash the game. Each shader goes through these checks once at startup (and again on each hot reload):

1. **Rules:** no bindings, entry points, `enable` directives or reserved names; the required function exists with the exact signature; at most 64 KiB of source.
2. **Parse and validate** with naga, with only the capabilities every target has (no `f16`, no storage buffers, no immediates).
3. **Portability:** naga translates the module to GLSL ES 3.00, the WebGL2 language, on every platform, not just on the web, so a shader that will not run in a browser fails on the developer's Mac too. An extra check rejects built-ins that naga emits but GLSL ES 3.00 lacks (see below).
4. **Pipeline creation** inside a wgpu error scope, so a driver or browser compiler error becomes a result instead of wgpu's default panic. On the web, the scope resolves asynchronously; until it does, items draw with the fallback.

A failure is reported once, as `shaders/flash.wgsl:12:7: error: ...` on stderr (the browser console on the web), and recorded in a shader status list that `game-capture` prints and the agent's capture description includes. A failed material draws its items with the plain built-in shader; a failed post pass is skipped. With hot reload on (development), a failed material draws a magenta checker instead, so the mistake is visible; this is an owner decision below.

### What WebGL2 cannot do

The web build uses WebGPU when the browser has it and WebGL2 otherwise, through wgpu's GL backend, which has naga translate WGSL to GLSL ES 3.00. Local experiments with naga 30.0.2 (not committed) found:

- The engine's prelude, a hit-flash material, a CRT pass with barrel distortion and a LUT, and a nine-tap blur with loops, const arrays and derivatives all translate to GLSL ES 3.00 and to MSL.
- Storage buffers and `textureNumLevels` are refused by naga's GLSL ES writer, and `f16` by validation without its capability. These are caught by the checks above.
- `textureGather`, `countOneBits`, `extractBits`, `firstLeadingBit` and `reverseBits` translate without error into `textureGather`, `bitCount`, `bitfieldExtract`, `findMSB` and `bitfieldReverse` under `#version 300 es`. Those are GLSL ES 3.10 functions, so a browser would reject them at pipeline creation. `pack4x8unorm` fails in the writer (`packUnorm4x8` is also 3.10). The portability check therefore carries a deny list of these built-ins, so they fail at validation with a clear message on every platform.

The limits a shader author must respect, and the engine stays within: no storage buffers or storage textures, no compute, no `f16` or 64-bit types, no texture gathers or level queries, no 3.10 bit functions, 16 KiB per uniform block, at most 15 inter-stage variables (the engine's entry points use at most 8, which also fits the iOS simulator's 15), and render target formats limited to `Rgba8UnormSrgb` (and `Rgba16Float` inside bloom only where the device can render to it).

On WebGPU in a browser, wgpu hands the WGSL to the browser's own compiler, which applies the full WGSL uniformity analysis. naga's is weaker, so a derivative (`dpdx`, `fwidth`) inside non-uniform control flow could pass here and fail there. The helpers avoid implicit derivatives, the guide warns about this, and the async error scope turns any such failure into the fallback.

### Hot reload

`linterna::play::<G>(config).shader_dir(path)` watches a folder during development, the same way `config_file` watches the config. The runner already polls the config file's modification time every 30 frames; the shader watch polls on the same beat, with no new dependency. A changed `<name>.wgsl` is re-checked; if it passes, its pipeline is replaced for the next frame, and if not, the previous good version stays and the error is printed. A deleted file reverts to the embedded source. The session is untouched. The watch does nothing on the web or iOS (there is no source folder) or when the folder does not exist.

## Post-processing built-ins

| Pass | Parameters | Default stage | Notes |
| --- | --- | --- | --- |
| Bloom | threshold, intensity, radius | World | Downsample and blur chain at half resolution and below; quarter resolution and fewer levels on the Reduced tier |
| CRT | curvature, scanline strength, mask strength | Final | Barrel distortion, scanlines at virtual-pixel spacing, an aperture mask |
| Grade | exposure, contrast, saturation, tint | World | Simple and cheap |
| LUT | an atlas sprite holding a 16-cube strip (256 by 16), strength | World | Lets an artist grade in an image editor |
| Vignette | strength, radius, colour | World | |
| Pixelate | cell size in virtual pixels | World | For effects; the fixed low resolution mode is the right tool for real pixel art |
| Chromatic aberration | offset in virtual pixels | Final | |
| Custom | a post shader name, sixteen numbers, two textures | either | |

Passes run in list order, ping-ponging between two scene-sized textures.

## Captures, replays and tools

Today the window and the capture paths build their frames separately, and they have already drifted: the agent's `capture` tool calls `capture_clear`, which ignores the game's ambient light, while `game-capture` and bug reports use `capture_with_ambient`. This design adds one `GameFrame` gathered from a game (draw lists, view, background, ambient, plan, tick, interpolation fraction, shader set) and one composer that draws it, used by the window, the web player, `game-capture`, bug reports and the agent. The composer renders into engine-owned `Rgba8UnormSrgb` textures and only the last step differs: a copy into the surface (often `Bgra8UnormSrgb`) or a readback. The contract requires the two to be byte-identical after channel order on the same adapter.

Replays need nothing new: they hold config, seed and inputs, and a replayed state renders the same plan. The capture description (`render::capture::describe`) gains a summary of the plan (cameras, targets, passes and any shader fallbacks), as an additive suffix, so an agent can see why a frame looks the way it does.

## Input and audio with several cameras

Mouse positions in world space are mapped through one camera before each tick, per the input contract. With several cameras, that is the camera marked `pointer` (by default the lowest id), through its own viewport. The audio listener follows the camera marked `listener` (by default the lowest id). Recorded inputs hold world positions, so replays are unaffected.

## Limits and degradation

| Limit | Value |
| --- | --- |
| Cameras with viewports | 4 |
| Render targets per frame | 8 |
| Target side | the device's maximum 2D texture size, at most 4096; 2048 on the Reduced tier |
| Target memory pool | 64 MiB desktop, 32 MiB web and iOS |
| Post passes | 8 in each main stage, 4 per camera, 4 per target |
| Registered shaders | 64, at most 64 KiB each |
| Materials used in one frame | 32 |
| Parameters | 16 per material or pass, 4 per item, 2 extra textures |

Anything over a limit is dropped in a fixed order (highest ids and last passes first) with one warning, never an error. A target larger than the device allows is clamped per side and still shows its whole view.

Performance budgets, to be measured with the headless frame benchmark and then frozen, as the physics budgets were: plan resolution under 0.2 ms of CPU at the maximum plan; on this Mac class at 1920 by 1080, each simple pass under 0.3 ms of GPU, bloom under 0.8 ms and a retro chain (bloom, grade, vignette, CRT) under 1.5 ms; in a browser on WebGL2 at 1280 by 720, the same chain under 3 ms.

Two quality tiers, picked by platform and never by measured frame time (so captures stay predictable): **Full** on desktop and on WebGPU in a browser, **Reduced** on WebGL2 and on iOS. Reduced runs bloom at quarter resolution with three levels instead of five and caps targets at 2048 per side; everything else is the same. A game or a player setting can force a tier. Headless captures default to Full; bug reports use the tier the window used.

Two existing web limits matter here. The web build asks for `Limits::downlevel_webgl2_defaults()`, which caps every texture, including the surface, at 2048 pixels per side, below what most browsers allow; a 4K display with a full-width canvas would exceed it. It should ask for the WebGL2 defaults raised to the adapter's texture size (`using_resolution(adapter.limits())`). And the light buffer is `Rgba16Float`, which WebGL2 can render to only with the `EXT_color_buffer_float` extension; it works in the browsers tested so far, but the platform lane should check the format's capabilities and fall back to `Rgba8Unorm`, as bloom will.

## Alternatives considered

- **An imperative render callback with GPU access** (`fn render(gpu, encoder)`). Most powerful, but it exposes wgpu to games, cannot be checked against the determinism boundary, cannot run on every platform without each game handling it, and a capture could not reproduce the window. Rejected for a declarative plan.
- **A general render graph crate.** Too much machinery for 2D, and another dependency. The fixed pass order above covers the uses in scope.
- **Post passes set once on the `Play` builder.** Simpler, but effects could not follow the state (a vignette that pulses when hurt), and headless tools would not see them unless each one were wired. Rejected for the trait method.
- **HDR scene textures (`Rgba16Float`)** so lights go above 1 and bloom is physically based. Better looking, but WebGL2 cannot always render to float formats, readbacks would need conversion, and existing pixels would change. Left for later; the plan can gain a scene precision setting additively.
- **Feedback targets (reading the previous frame)** for trails and smears. Useful, but a capture of one state could no longer reproduce the window. Left out of this version.
- **A side channel instead of a new `DrawItem` variant** for drawing a target. Materials do use a side channel (`DrawList::push_material`, parallel to the existing per-item `Space`), because they modify existing items. Drawing a target is a new kind of item, so it gets a variant, as `Light` did.

## Risks

- **Browser compilers are stricter than naga.** Mitigated by translating to GLSL ES on every platform, the deny list, helpers without implicit derivatives, and async error scopes with fallbacks. A residual risk remains for unusual shaders; the WebGL2 conformance test runs in a headless browser locally.
- **Cross-GPU differences in filtering and transcendentals.** Mitigated by the three comparison classes and by CPU reference implementations for each built-in on small images.
- **8-bit ping-pong banding** across many passes. Acceptable for this style of game; a later HDR option fixes it.
- **Pipeline compile hitches.** All registered shaders are compiled at renderer creation, not at first use.
- **Split-screen cost.** Four cameras draw the world four times; culling per camera keeps each pass to its own view. The budget is measured on the survival game.
- **Scope creep in the plan.** The plan is data with a fixed pass order. Anything that needs a different order (a target sampled mid-chain, a pass between two cameras) is a new, additive contract change, not a free-form graph.

## Open questions for the owner

All five were approved on 2026-12-07 with the recommended answers; see the Decisions section of the contract.

1. **Bad shaders in development:** draw failed materials as a magenta checker while hot reload is on (recommended), or always fall back silently to the plain sprite?
2. **`DrawItem::Target` as a new enum variant.** It breaks only code that matches `DrawItem` exhaustively outside the engine; every match outside `game` and `render` in this repository (Wickwood's HUD, the playground, Lantern and runtime tests) has a wildcard arm. `Light`, and `Fill` and `StyledText` on the F-100 branch, were added the same way, treated as backward-compatible features. Agree?
3. **A headless OpenGL ES lane in the gate image.** Adding EGL and llvmpipe to the Modal image would let the cloud gate run wgpu's GL backend, close to what WebGL2 runs. It is a gate image change, so it must land first and be approved. Worth it, or is the local headless-browser check enough?
4. **Quality tiers:** WebGL2 and iOS default to Reduced, never switching by frame time. Agree, or should iOS start at Full and drop to Reduced only on older devices?
5. **Hot reload scope:** on whenever `shader_dir` is set and the folder exists (like `config_file`), or only in debug builds?

The `naga` crate becomes a direct dependency of `render` (with `wgsl-in` and `glsl-out`, the same 30.0.2 already in the lock file through wgpu), which falls under the standing approval for new crates; its gate approval lands before the shader lane.
