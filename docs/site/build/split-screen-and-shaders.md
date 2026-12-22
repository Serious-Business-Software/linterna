---
title: "Split screen, render targets, shaders and post effects"
weight: 150
description: "Game::render describes how a frame is drawn, apart from what is drawn: cameras with viewports, offscreen render targets, post passes, scene transitions and your own WGSL shaders."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers `Game::render`, which describes how a frame is drawn, apart from what is drawn: cameras with viewports, offscreen render targets, post passes, scene transitions and material shaders. It is called on a cleared `RenderPlan` after `draw` each tick and only reads the state, so it never changes a hash, a replay or the agent's view of the game. A game without it draws exactly as before. `crates/samples/src/tag.rs` (`cargo run -p samples --bin tag`) uses every part:

```rust,fragment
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

- **Cameras** replace the game's `view`. Screen items draw once, over all of them. The mouse and the sound listener follow the lowest camera id unless one sets `.pointer()` or `.listener()`. A camera can also set its own `.layers(range)`, `.ambient(n)`, `.clear(color)` and `.post(pass)`. At most 4 cameras are used; extra ones are dropped with a warning.
- **Render targets** draw either the world's items in a layer range (`.layers(-2..=3)`) through their own view, or their own list (`.list()`). Draw one anywhere with `DrawItem::Target`, in the world or on the screen. A target may draw only lower-numbered targets inside it. At most 8 targets are used, each side is at most 4096 pixels (2048 on the reduced quality tier), and the targets share a memory pool of 64 MiB (32 MiB on the web, iOS and Android); a target that does not fit is dropped or clamped, with a warning. `.filter(Filter::Linear)` smooths a target when it is drawn scaled; the default `Filter::Nearest` keeps pixels sharp.
- **Post passes** run in the `World` stage (over the scene after lighting, under the HUD), the `Final` stage (over everything), or per camera and per target. A stage holds at most 8 passes and a camera or target at most 4; the passes past the limit are dropped with a warning. The built-ins are `Bloom`, `Crt`, `Grade`, `Lut`, `Vignette`, `Pixelate`, `Chromatic` and `ColorFilter` (see [Colour vision filters](colour-vision-filters.md)); `PostPass::Custom` runs your own. `plan.resolution(Resolution::Fixed { size, scale, hud })` draws the scene at a fixed low resolution and scales it up, by whole pixels with `Scale::Integer` or by the largest factor that fits with `Scale::Fit`; `hud` is `HudResolution::Native` (screen items draw after the upscale, at the output's resolution) or `HudResolution::Fixed` (they draw into the low resolution scene).
- **Scene transitions** (`ScreenTransition` in the prelude) fade, wipe from an edge (`TransitionShape::Wipe(WipeFrom::Left)` and so on) or close an iris over a few ticks. Keep one in your state with a tick count `now` (ticks run, bumped at the end of `tick`): `ScreenTransition::new(TransitionShape::Iris, Rgba::new(0, 0, 0, 255), now, 20)`, optionally `.center([x, y])` in virtual screen pixels for the iris and `.hold(n)` for the covered ticks after the swap (2 by default). In `tick`, swap scenes when `swap_due(now)` (exactly one tick, the first fully covered one) and drop it once `done(now)`; in `render`, `if let Some(p) = t.post(now) { plan.post(PostStage::Final, p) }` after every other pass. The cover reaches the letterbox bars and hides the HUD, UI, captions and debug overlay too, and over the pass limit the plan keeps it and drops an earlier pass. A colour with alpha below 255 never fully hides the swap. For a plain fade of the scene alone under the HUD, a `PostPass::Grade` with a falling `exposure` in the `World` stage also works.
- **Materials** are your own WGSL for one sprite. Register the source in `Game::shaders` and draw the item with `push_material`:

```rust,fragment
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

A material file holds `fn material(i: LnMaterialIn) -> vec4<f32>` and a post file `fn post(i: LnPostIn) -> vec4<f32>`, plus any helpers; register a post shader with `ShaderSource::post(name, source)` and run it with `PostPass::Custom { shader, params, textures }`. What a shader can read:

- `LnMaterialIn`: `i.uv`, `i.source_uv`, `i.tint`, `i.custom` (the item's four values) and `i.frag_px`; `ln_sprite(i)` is the item's own colour as the plain sprite shader would draw it.
- `LnPostIn`: `i.uv` and `i.px`; `ln_source(uv)` and `ln_source_px(px)` read the picture the pass is working on.
- `ln_param(n)` for n from 0 to 3, each a `vec4` (sixteen values in all), set per material with `plan.material_params` or per pass in `PostPass::Custom { params, .. }`; `ln_extra0(uv)` and `ln_extra1(uv)` sample the two optional extra textures (a render target or a sprite frame, as `TextureRef`).
- `ln_frame`: `time` (seconds of game time), `tick`, `tick_rate`, `resolution`, `texel` and `virtual_px`.

Names starting with `ln_` or `Ln` are reserved for the engine, bindings and entry-point attributes are not allowed, and a shader file may be at most 64 KiB. Materials apply to sprites, sprite rects, transformed sprites, render targets and fills; the renderer draws any other item plainly (a mesh included). An item with a material keeps normal alpha blending, so it cannot also use a blend mode (see [Colour and see-through shapes](colour-and-alpha.md)). One frame draws at most 32 different materials, and items of any further material draw plainly.

The engine checks every shader when the game starts, including that WebGL2 can run it. A shader that fails is reported once on standard error as `shaders/flash.wgsl:3:12: parse: ...` and the game keeps going: a material draws the sprite plainly and a post pass does nothing. Nothing panics.

## Edit shaders while the game runs

```rust,fragment
linterna::play::<Tag>(TagConfig::default())
    .shader_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders"))
    .run()
```

With `shader_dir` set to a folder that exists, the window reads `<folder>/<name>.wgsl` for each registered shader about twice a second (every 30 frames). A saved file that passes the checks draws from the next frame; one that fails prints its error with the line and column and the last good version keeps drawing; deleting the file goes back to the source embedded in the game. While the watch is on, a material that fails draws as magenta and black squares so it is easy to spot. The session is never restarted, so ticks and hashes carry on. The folder above exists only on your machine, so a shipped game simply embeds its shaders; `shader_dir` and the watch are not available on the web, iOS or Android. `.quality(Quality::Reduced)` picks the cheaper tier (smaller bloom and targets, and hard shadow edges only, see [Normal maps and shadows](normal-maps-and-shadows.md)), which WebGL2, iOS and Android use by default; a game's own `plan.quality(...)` wins over it.

`linterna::screenshot` draws through the same plan and shaders when you open it with `Screenshots::for_game::<G>(None)` (a plain `Screenshots::new()` knows none of your game's shaders). `Screenshots::described` also returns a line naming the plan and any warning or shader fallback, which makes a good test that a shader still draws.
