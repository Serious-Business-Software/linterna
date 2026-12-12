# Linterna portrait screen contract (E5)

## Purpose and scope

Let a game choose the size and placement of its virtual screen (`Space::Screen`), so portrait games get a portrait frame, and make the UI toolkit, the host overlays, the renderer, the pointer and every host follow it, with safe areas on desktop, iOS and the web and a stated set of requirements for Android. Land the types, the fixed placement rule, the conversion from points to frame units and an executable conformance suite before the production steps. The plain-language design, alternatives, risks and open questions are in [2026-12-12-portrait-screen-design.md](2026-12-12-portrait-screen-design.md). It amends the [UI toolkit contract](2026-12-07-ui-toolkit-contract.md) (rules 9, 10 and 17 and the default host types), recorded at the end of that document.

Covered: `Game::SCREEN`, `game::screen` (`Screen`, `ScreenFit`, `ScreenAlign`, `ScreenView`, `Placement`, `ScreenSetup`), the placement rule, bleed, points to frame units, the window's starting size, pointer and touch mapping, the safe area each host reports, `DrawCtx::screen`, the composer, capturer and legacy renderer, the transition cover and `LnFrame::virtual_px`, the UI toolkit's frames and touch areas, host overlays, `game-capture`, the agent, the web player's CSS insets, and Android's requirements. Outside: fitting the world camera into the frame, rotating a running game between orientations, per-frame screen changes, E1's edge band contact rule and covers (E5 only gives them the numbers), and the Android host itself (E2).

## Current path

- [game::draw](../../../crates/game/src/draw.rs) fixes `SCREEN_SIZE = [1280, 720]`; `Space::Screen` is that screen letterboxed into the drawable.
- [render::frame](../../../crates/render/src/frame.rs) `letterbox(size)` and `screen_camera()` use it; the [plan](../../../crates/render/src/plan/mod.rs) puts `Pass::Screen { rect: letterbox(hud) }`; the [pipeline](../../../crates/render/src/pipeline.rs) sets the screen viewport to the letterbox and scissors clips through it (`clip_scissor`); the [transition](../../../crates/render/src/post/transition.wgsl) shader and its [reference](../../../crates/render/src/post/reference.rs) place pixels on 1280 by 720; [LnFrame](../../../crates/render/src/plan/uniforms.rs) `virtual_px` is the output height over 720.
- [runtime](../../../crates/runtime/src) maps the pointer through `letterbox` in `input_state.rs`, `input/gestures.rs`, `ui_feed.rs` and `input/touch_pad.rs`; `platform::safe_area` turns iOS insets into a `SafeArea` inside the letterbox; the window opens at 1280 by 720 logical; toasts, captions, the Controls panel and the touch pad lay out on 1280 by 720.
- [ui](../../../crates/ui/src) lays out on `ui::SCREEN = [1280, 720]` (`layout/place.rs`, `input.rs`, `draw.rs`, `draw/overlay.rs`), grows touch areas to 48 (`layout/hit.rs`), and takes the safe area as `UiEnv::safe_area`.
- [game::platform](../../../crates/game/src/platform.rs) has `Orientation`, `SafeArea` (inside the 16:9 screen) and `SafeView` (world units, M-30); [DrawCtx](../../../crates/game/src/progress.rs) carries the platform, the safe view and the record. Frozen tests build `Platform` and `SafeArea` with full literals, so neither gains a field.
- The [web player](../../../crates/web/src/player.rs) uses 1280 by 720 and has no safe area. The [agent](../../../crates/agent/src) lays out with `UiEnv::headless()` and captures at a given size. `game-capture` defaults to `1280x720`.

## Contract seam

Types live in a new module `game::screen`, re-exported at the crate root and from `linterna::prelude` (`Screen` only). Signatures omit visibility and bodies; every type is `Clone + Copy + Debug + PartialEq + Eq`.

```rust
// game::screen
enum ScreenFit { Output, Safe }                 // Default: Output
enum ScreenAlign { Center, BottomOnPhones }     // Default: Center

/// A game's virtual screen and how hosts place it. Not state: sessions, hashes and replays never read it.
struct Screen {
    pub size: [u16; 2],        // virtual pixels, each 1..=4096
    pub fit: ScreenFit,
    pub align: ScreenAlign,
    pub bleed: bool,           // screen items may draw past the frame, into the bars
    pub min_points: [u16; 2],  // the smallest safe area supported, in points or dp, each at least 1
    pub touch_target: u16,     // the UI's minimum touch hit area, in virtual pixels
}
impl Screen {
    const LANDSCAPE: Screen;   // [1280, 720], Output, Center, no bleed, min [568, 320], touch 48
    const PORTRAIT: Screen;    // [720, 1280], Safe, BottomOnPhones, bleed, min [320, 568], touch 100
    /// Output, Center, no bleed, touch 48, min [568, 320] when w >= h else [320, 568]. Panics (a compile error in
    /// a const) when a side is 0 or above 4096.
    const fn new(w: u16, h: u16) -> Screen;
    const fn fit(self, f: ScreenFit) -> Screen; const fn align(self, a: ScreenAlign) -> Screen;
    const fn bleed(self, on: bool) -> Screen;
    const fn min_points(self, w: u16, h: u16) -> Screen;     // each clamped to at least 1
    const fn touch_target(self, px: u16) -> Screen;
    /// Frame units that are at least `pt` points on every supported screen (rule 3).
    const fn points(&self, pt: u16) -> u16;
    /// Whether a safe area of `safe_points` (width, height) is at least `min_points` on both sides.
    const fn fits(&self, safe_points: [u32; 2]) -> bool;
    /// Where the frame goes in a drawable (rule 1).
    fn place(&self, drawable: [u32; 2], insets: [u32; 4], phone: bool) -> Placement;   // insets: left, top, right, bottom
    /// The frame itself as a view: [0, 0, w, h].
    fn frame_view(&self) -> ScreenView;
}
impl Default for Screen { /* LANDSCAPE */ }

/// A rectangle of the virtual screen by its edges, in whole virtual pixels; may extend past the frame.
struct ScreenView { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

/// The result of `Screen::place`.
struct Placement {
    pub rect: [u32; 4],        // the frame in drawable pixels: x, y, w, h
    pub view: ScreenView,      // what the whole drawable shows, in virtual pixels
    pub safe: SafeArea,        // the safe area inside the frame, in virtual pixels
}

/// What a renderer needs to place the screen: the game's screen, the device's insets in pixels of the output
/// being drawn, and whether it is a phone or tablet. Default: LANDSCAPE, no insets, not a phone.
struct ScreenSetup { pub screen: Screen, pub insets: [u32; 4], pub phone: bool }
impl ScreenSetup {
    fn place(&self, output: [u32; 2]) -> Placement;
    /// `insets` scaled from an output of `from` pixels to one of `to` pixels, each side rounded up.
    fn scaled(&self, from: [u32; 2], to: [u32; 2]) -> ScreenSetup;
}

// game
trait Game { /* ... */ const SCREEN: Screen = Screen::LANDSCAPE; }
// Shell<G> forwards SCREEN like ORIENTATION.
struct DrawCtx<'a> { /* ... */ pub screen: Option<ScreenView> }   // None: the frame exactly (plain() sets None)

// render (each old function stays and is the LANDSCAPE case of its sibling; frozen tests keep calling it)
fn plan::resolve_for(plan: &RenderPlan, out: [u32; 2], caps: &DeviceCaps, quality: Quality, setup: &ScreenSetup)
    -> (Resolved, Vec<PlanWarning>);                                   // resolve(..) == resolve_for(.., &default)
fn frame::screen_camera_in(setup: &ScreenSetup, area: [u32; 2]) -> (Camera, [u32; 4]);   // camera, screen viewport (rule 5)
fn frame::build_frame_on(prev: &DrawList, curr: &DrawList, t: f32, camera: &Camera, screen: &Camera, out: &mut Frame);
fn pipeline::clip_scissor_in(clip: ClipRect, frame: [u32; 4], size: [u16; 2], bleed: Option<[u32; 4]>) -> [u32; 4];  // rule 5; Some(bounds) with bleed
impl SpriteRenderer { fn set_screen(&mut self, setup: ScreenSetup); }   // screen viewport and clips in draw_frame
impl Composer { fn set_screen(&mut self, setup: ScreenSetup); }         // from the next frame; insets in output pixels
impl Capturer { fn set_screen(&mut self, setup: ScreenSetup); }
impl Builtin { fn on_screen(self, frame: [u32; 4], size: [u16; 2]) -> Builtin; }   // transition rows 2 and 3, rule 6
impl reference::Context<'_> { fn screen(self, frame: [u32; 4], size: [u16; 2]) -> Self; }   // the CPU reference's rows
fn uniforms::frame_uniforms_px(tick: u32, tick_rate: u32, alpha: f32, area: [u32; 2], virtual_px: f32) -> LnFrame;
// frame_uniforms(.., out_height) == frame_uniforms_px(.., out_height / 720) as today

// game
impl SafeArea { fn rect_in(&self, size: [u16; 2]) -> [i32; 4]; }   // rect() == rect_in([1280, 720])

// runtime (constructors unchanged; everything defaults to LANDSCAPE until set_screen is called)
impl LiveInput { fn set_screen(&mut self, setup: ScreenSetup); }   // forwards to its state, gestures and UI feed
impl RunnerInput { fn set_screen(&mut self, setup: ScreenSetup); }
impl InputState { fn set_screen(&mut self, setup: ScreenSetup); }
impl Gestures { fn set_screen(&mut self, setup: ScreenSetup); }
impl UiFeed { fn set_screen(&mut self, setup: ScreenSetup); }
impl TouchPad { fn set_screen(&mut self, setup: ScreenSetup); }
fn platform::window_size(screen: Screen) -> [u32; 2];                       // logical pixels, rule 11
fn platform::window_min_size(screen: Screen) -> [u32; 2];                   // min_points, rule 3
fn game_runner::screen_setup<G: Game>(drawable: [u32; 2], insets_tblr: [u32; 4], phone: bool) -> ScreenSetup;
fn game_runner::shell_screen_check<G: Game>() -> Result<(), String>;      // called by play_shell and app::game_cmd
fn platform::screen_insets(insets_tblr: [u32; 4]) -> [u32; 4];              // (top, bottom, left, right) to (left, top, right, bottom)
impl Toasts { fn draw_on(&self, out: &mut DrawList, size: [u16; 2]); }      // draw(out) == draw_on(out, [1280, 720])
fn captions::draw_on(out: &mut DrawList, lines: &[String], scale: TextScale, safe: Insets, size: [u16; 2]);

// ui
struct UiEnv { /* ... */ pub screen: Screen }   // headless(): LANDSCAPE

// agent: DynSession gains fn screen(&self) -> Screen.
// web (a public module that also builds natively): fn web::screen::css_insets(left: f64, top: f64, right: f64,
//     bottom: f64, device_pixel_ratio: f64) -> [u32; 4]; fn web::screen::is_phone(coarse_pointer: bool, short_side_css: f64) -> bool;
```

`SCREEN_SIZE`, `ui::SCREEN`, `render::frame::letterbox`, `screen_camera()`, `build_frame`, `clip_scissor`, `SafeArea::rect`, `Toasts::draw` and `captions::draw` stay, documented as the `LANDSCAPE` values. Two engine pieces stay landscape only and say so in their docs: the immediate-mode `game::Ui` (it drops pointers outside 1280 by 720 inside `tick`, and changing that would change hashes; portrait games use the `game::widget` toolkit) and therefore `Shell`'s own menus and the host's Controls panel (F1), which the runner does not open on a screen other than `LANDSCAPE`, printing once why. Porting them is the UI contract's open question 3. Likewise `play_shell` and `game_cmd`'s shell path refuse to start a game whose `G::SCREEN` is not `LANDSCAPE`, with an error naming the reason, since `Shell` keeps `game::Ui` in its hashed state; `Shell` still forwards `SCREEN` so a direct `Session<Shell<G>>` (replays, the agent) reports the right screen.

## Fixed rules

1. **Placement.** All arithmetic is in `u64` with floor division unless stated. Let `[W, H]` be the drawable, `[l, t, r, b]` the insets and `[fw, fh]` the screen size. The region is `[0, 0, W, H]` for `Output`, and `[l, t, W - l - r, H - t - b]` for `Safe`, each length saturating at 0 (an inset larger than the drawable leaves an empty region at the inset's edge, its x or y clamped to at most `W` or `H`). In a region `[rx, ry, rw, rh]`: if `rw * fh <= rh * fw` then `bw = rw`, `bh = rw * fh / fw`, else `bh = rh`, `bw = rh * fw / fh`. `x = rx + (rw - bw) / 2`. `y = ry + (rh - bh) / 2`, except that with `BottomOnPhones` and `phone` it is `ry + rh - bh`. `rect = [x, y, bw, bh]`. For `LANDSCAPE` this equals `render::frame::letterbox([W, H])` for every size. Throughout this contract "for `LANDSCAPE`" means `setup.screen == Screen::LANDSCAPE`.
2. **What `place` reports.** `view`: when `bw` or `bh` is 0 it is `frame_view()`; else `left = -ceil(x * fw / bw)`, `top = -ceil(y * fh / bh)`, `right = ceil((W - x) * fw / bw)`, `bottom = ceil((H - y) * fh / bh)`, as `i32` saturating. `safe`: for `Safe` it is zero; for `Output` each side is `ceil(inside * virtual_len / box_len)` where `inside` is the part of that side's inset that lies over the frame (clamped to `0..=box_len`) and `box_len` the frame's length on that axis (at least 1), as `u16` saturating; for `LANDSCAPE` this equals today's `runtime::platform::safe_area` for every size and inset.
3. **Points.** With `[mw, mh] = min_points`, `points(pt) = ceil(pt * max(fw * mh, fh * mw) / (mw * mh))`, saturating at `u16::MAX`. `PORTRAIT.points(44) == 100`, `PORTRAIT.points(16) == 37`; `PORTRAIT.touch_target == PORTRAIT.points(44)`. `safe_points` is the drawable minus the insets, divided by the host's scale factor (points per pixel on iOS and the web, dp on Android). A host has a too-small window when `fits(safe_points)` is false; the desktop window's minimum inner size is `min_points` in logical pixels.
4. **Not state.** `Game::SCREEN`, `ScreenSetup`, `Placement` and `DrawCtx::screen` never reach `tick`, a hash, a replay or `Session`. The pointer is recorded in the game's virtual pixels, so the screen's size decides the range of recorded pointer positions; the placement decides only how device pixels map onto them.
5. **Drawing.** Every path that draws a game (the window, iOS, the web player, `Screenshots`, `game-capture`, F9 reports, the agent's `capture`) calls `set_screen` with `ScreenSetup { screen: G::SCREEN, .. }` before its first frame; a path that never calls it draws `LANDSCAPE` as today. Screen positions are baked into instances relative to the screen camera when the frame is built, so the composer's and capturer's legacy branches and every plan pass build frames with `build_frame_on` and the camera from `screen_camera_in`; the public `build_frame`, `runtime::build_view_frame` and `Gfx::present_frame` stay `LANDSCAPE`. `screen_camera_in(setup, [W, H])` with `p = setup.place([W, H])` and `[x, y, bw, bh] = p.rect`: without bleed it returns the camera over the screen's size (centre exactly `[fw / 2, fh / 2]`, raw `fw * 32768` and `fh * 32768`, and half extents `[fw / 2, fh / 2]` in `f32`; for `LANDSCAPE` this is `screen_camera()`) and the viewport `p.rect`; with bleed it returns the viewport `[0, 0, W, H]` and the camera with centre `((W / 2 - x) * fw / bw, (H / 2 - y) * fh / bh)` and half extents `(W / 2 * fw / bw, H / 2 * fh / bh)`, computed in `f64` from the integers and narrowed once, so output pixel `p` maps to virtual `(p - x) * fw / bw` across and `(p - y) * fh / bh` down. `p.view` is only what is reported to the game. `resolve_for` puts the frame, `setup.place(hud).rect` (zero when the frame is empty), in `Pass::Screen { rect }`. The composer's screen job draws with `areas = [rect, rect]` without bleed (as today) and with `areas = [[0, 0, hud_w, hud_h], viewport]` with bleed, so the scissor never cuts bleed items at the frame; clips map through the frame `setup.place(target).rect`, computed per draw for the target being drawn. This mapping applies only to the `Pass::Screen` job and the legacy `draw_frame`; target passes that draw screen items keep today's clip mapping, so the renderer takes the frame and screen size per call (cleared after the job), not as a renderer-wide setting. `Composer::set_screen` forwards the setup to both of its renderers (the output renderer and the scene renderer). The legacy `draw_frame` path uses the setup's viewport for screen batches in place of `letterbox`. A clip maps through the frame rect: each edge is `rect.x + floor_div(v * bw, fw)` across and `rect.y + floor_div(v * bh, fh)` down, in `i64` with Euclidean division, then clamped: without bleed `v` is first clamped to `0..=fw` (or `fh`), which for `LANDSCAPE` is exactly today's `clip_scissor`; with bleed the pixel edge is clamped to `bounds` (the target). Under `Resolution::Fixed` with a scene-sized HUD the setup is `scaled(output, hud)`.
6. **Post passes.** For `LANDSCAPE` the transition's rows 2 and 3 stay zero and `LnFrame::virtual_px` stays the output height over 720, so nothing changes. For any other screen the composer calls `Builtin::on_screen(rect, size)` on the transition, which sets row 2 to the frame `rect` in the pass's pixels and row 3 to `[fw, fh, 0, 0]` and re-clamps the iris centre to `-fw..=2fw` by `-fh..=2fh` (after `builtin`'s landscape clamp, so a centre beyond the landscape range stays at that range's edge); the reference reads the same rows through `Context::screen`. When row 3's first value is 0 the shader and reference use today's formula; otherwise they place pass pixel `p` at virtual `(p - row2.xy) * row3.xy / row2.zw`, with the wipe bounds the area's corners mapped the same way and the iris's far corner measured from them. `virtual_px` for other screens is `bh / fh` (`frame_uniforms_px`), where `bh = setup.place([w, h]).rect[3]` for the output the pass belongs to (the scene or the HUD, the same output whose height today's `out_height` argument gives), computed in `f64`, narrowed once, and 0 when the frame is empty.
7. **Pointer and touch.** Every host maps (through each mapper's `set_screen`) a drawable pixel to Q16 virtual pixels by today's formulas with the letterbox replaced by `place(..).rect` and `SCREEN_SIZE` by the screen size; a pixel outside `rect` lands outside `0..fw` by `0..fh` (the bleed included), as the bars do today. `LANDSCAPE` gives byte-identical recorded inputs.
8. **Safe area and view.** Hosts set `Platform::safe_area` to `place(..).safe` and `DrawCtx::screen` to `Some(place(..).view)` whenever they know the drawable; headless paths set `Some(view)` for their capture size. With `Safe` fit the whole frame is safe, so `Frame::Safe` equals `Frame::Screen`.
9. **Host inputs.** Insets are always passed to `place` as (left, top, right, bottom); the runner's existing readings in (top, bottom, left, right), and `safe_fractions`, which keeps that order, go through `screen_insets`. Desktop: no insets, not a phone. iOS: the window's safe-area insets (today's reading) in drawable pixels, a phone. Web: pages set `viewport-fit=cover` in their viewport meta; the player reads the computed `env(safe-area-inset-*)` of a fixed probe element on every resize and passes them through `css_insets` (each CSS value times the device pixel ratio, rounded up; a negative or non-finite value counts as 0); it is a phone when `is_phone` holds: a coarse primary pointer and a shorter screen side under 600 CSS pixels (E1's test), which also sets the web player's `Platform::mobile`. Headless: no insets, not a phone, unless the caller's setup says otherwise. Every host re-places on every resize and insets change.
10. **Android requirements (E2).** The Android host feeds `place` the drawable in pixels and, per edge, the maximum of the system bars, the display cutout and (with gesture navigation) the system-gesture insets, from `WindowInsets` on every insets change; it is a phone; it maps touches by rule 7; it converts dp with the display density for `fits`; it locks to `Game::ORIENTATION`; and it passes the same conformance tests 1, 5 and 7 through its own event path.
11. **Window size.** A desktop window opens at `window_size(screen)` = `size * min(1, 1280 / fw, 720 / fh)` logical pixels, computed in `f64` and each side rounded half away from zero: 1280 by 720 for `LANDSCAPE`, 405 by 720 for `PORTRAIT`.
12. **UI toolkit.** Layout uses `env.screen.size` wherever it used `[1280, 720]`: `Frame::Screen` is `[0, 0, fw, fh]`, `Frame::Safe` the screen inset by `env.safe_area`, a world point maps to `x = fw / 2 + dx * (fh / 2) / half_height`, `y = fh / 2 - dy * (fh / 2) / half_height` (each floored; this is exact only where the world view and the frame coincide, which holds for `LANDSCAPE`; for other screens world anchors are a best effort, since fitting the world into the frame is outside this contract), tooltips and world panels stay inside the safe area of that screen, the modal scrim covers `[0, 0, fw, fh]`, and a pointer is on the screen when it lies in `0..fw` by `0..fh`. Touch hit areas grow to at least `env.screen.touch_target` square (rule 10 of the UI contract, which said 48). With `LANDSCAPE` every layout, draw list, hit and recorded action is byte-identical.
13. **Host overlays.** Toasts (`draw_on`) replace `SCREEN_SIZE` with the screen's size and nothing else (they still ignore the safe area). Captions (`draw_on`) replace `SCREEN_SIZE` with the screen's size and keep today's safe-area rule. On-screen touch controls place their pieces from the screen's size: the stick rests at `(180, fh - 160)`, Action at `(fw - 120, fh - 120)`, Start at `(fw / 2, 40)`, the Start zone and the stick's left half measured from `fw / 2`; dead zones, knob reach and sizes stay in virtual pixels. With `LANDSCAPE` every overlay's draw list and every touch-pad press is byte-identical.
14. **Captures.** `game-capture` without `--size` captures at the screen's size; an explicit `--size` keeps working. The agent's `capture` keeps its required `size` and only gains `set_screen`. `Screenshots` and F9 reports keep their 1280 by 720 default size for `LANDSCAPE`; for any other screen they capture at the screen's size (720 by 1280 for `PORTRAIT`). All of them set `DrawCtx::screen` to the placement's view at the capture size. The agent's `ui` command lays out with `env.screen = G::SCREEN`.

## Error behavior

| Situation | Result | Report |
| --- | --- | --- |
| `Screen::new` with a side of 0 or over 4096 | Panic; a compile error when used in a const | The panic message names the side |
| Insets larger than the drawable | An empty region; the frame has zero size; nothing on the screen is drawn and every pointer lands outside | None |
| Drawable of zero size | `rect` zero, `view` the frame | None |
| A host that never calls `set_screen` | Draws `LANDSCAPE` | None |

No path panics on any drawable, inset or pointer value.

## Changes that reach landscape games

Two host changes touch every game but never state, a hash or a recorded input: the desktop window gets a minimum inner size of `min_points` logical pixels (568 by 320 for `LANDSCAPE`, below which nothing was usable anyway), and the web player sets `Platform::mobile` on phone browsers (`is_phone`), which a game may read in `draw_on` to show touch prompts. Everything else is byte-identical for `LANDSCAPE`.

## Comparison classes

As in the UI contract: **Exact** for CPU outputs and same-adapter captures (every `LANDSCAPE` comparison against the parent is Exact), **Near** for goldens across adapters.

## Conformance gate

Each test lands in a new file, red first, and is frozen from then on.

| # | Test | Asserts | Class | Step |
| --- | --- | --- | --- | --- |
| 1 | `game/tests/screens_place_exactly.rs` | Rules 1 and 2 against hand-computed vectors: `PORTRAIT` on 1179 by 2556 with insets (59 and 34 points at 3x), 750 by 1334, 320 by 568 at 2x, a wide desktop window, an empty region; `LANDSCAPE` equals `letterbox` and the old safe-area function over a sweep of sizes and insets; bottom on phones, centre otherwise; `view` and `safe` | CPU, Exact | E5-1 |
| 2 | `game/tests/points_convert_at_the_smallest_screen.rs` | Rule 3: `points(44) == 100`, `points(16) == 37` for `PORTRAIT`, `LANDSCAPE` values, rounding up, saturation, `fits` at the edges, builders, `new` panics | CPU, Exact | E5-1 |
| 3 | `game/tests/games_choose_their_screen.rs` | `Game::SCREEN` defaults to `LANDSCAPE`; `Shell` forwards it; `DrawCtx::plain().screen` is `None` | CPU, Exact | E5-1 |
| 4 | `render/tests/screen_pass_follows_the_placement.rs` | `resolve_for`'s `Pass::Screen` rect for `PORTRAIT` with insets and phone, under native and fixed resolution, and `resolve` equal to `resolve_for` with the default setup; `screen_camera_in` with and without bleed; `clip_scissor_in` with negative and past-the-frame clips, and equal to `clip_scissor` for `LANDSCAPE` | CPU, Exact | E5-2a |
| 5 | `render/tests/portrait_screens_draw_in_their_frame.rs` | A `PORTRAIT` draw list of fills at the frame's corners and one past its top: without bleed the outside item is cut, with bleed it shows in the bar; edges land on the placed pixels; a `LANDSCAPE` setup draws byte-identical to no setup | SW, Exact | E5-2b |
| 6 | `render/tests/transition_covers_the_portrait_frame.rs` | Rule 6: `Builtin::on_screen` rows and centre clamp; each shape on a `PORTRAIT` placement against the CPU reference with `Context::screen` (Near); full coverage covers bars and frame; `frame_uniforms_px`; zero rows reproduce today's output | SW, Near | E5-3 |
| 7 | `ui/tests/portrait_layout_places_on_the_game_screen.rs` | Rule 12: nine anchors on screen and safe frames of `PORTRAIT`, world points, tooltip clamp, scrim, `on_screen`, touch areas of 100 clipped from neighbours; `LANDSCAPE` env equals the headless layout | CPU, Exact | E5-4 |
| 8 | `runtime/tests/pointer_maps_through_the_placement.rs` | Rule 7 through `set_screen` on `InputState`, `Gestures`, `UiFeed`, `TouchPad` and `LiveInput` on `PORTRAIT` (phone with insets, desktop window); bleed pixels land outside; `LANDSCAPE` byte-identical; `window_size`; `screen_insets`; rule 8's safe area; `SafeArea::rect_in` | CPU, Exact | E5-5a |
| 8b | `runtime/tests/runners_place_the_games_screen.rs` | E5-5b with a portrait fixture, headless, through the pure helpers only (never `play_shell` or a window): `window_size` and `window_min_size`, `screen_setup` for a drawable and iOS-ordered insets, `shell_screen_check` refusing with its message; a landscape fixture unchanged | CPU, Exact | E5-5b |
| 9 | `runtime/tests/overlays_follow_the_screen.rs` | Rule 13: `Toasts::draw_on`, `captions::draw_on` and touch-pad placement on `PORTRAIT`; equal to the old functions for `LANDSCAPE` | CPU, Exact | E5-6 |
| 10 | `agent/tests/agents_lay_out_portrait_games.rs` | Rule 14: the `ui` command for a portrait fixture lays out on 720 by 1280; `DynSession::screen` | CPU, Exact | E5-7 |
| 10b | `app/tests/captures_use_the_games_screen.rs` | Rule 14: `Screenshots` and F9 sizes for portrait and landscape, `game-capture`'s default size, `DrawCtx::screen` in captures | CPU, Exact | E5-7 |
| 11 | `web/tests/css_insets_become_drawable_pixels.rs` | Rule 9's `css_insets` (rounding up, ratio, negative and non-finite values as 0) and `is_phone`, built natively | CPU, Exact | E5-8 |
| 12 | `samples/tests/portrait_ui_matches_goldens.rs` | A portrait sample (title menu, HUD with a pause button in the top corner, settings modal) captured headless at 720 by 1280, at 1179 by 2556 with phone insets (bleed backdrop above the bottom-aligned frame) and at 1280 by 720 desktop (centred); every tap target at least `points(44)` and outside `points(16)` of the frame's edges | SW, Near; CPU for the sizes | E5-9 |

## Steps and landing order

One lane, in order, each step at most 300 changed lines of non-test source (the sample in E5-9 may take 600 as a game crate):

| Step | Content | Tests |
| --- | --- | --- |
| E5-1 | `game::screen`, `Game::SCREEN`, `Shell` forwarding, `DrawCtx::screen`, prelude name | 1, 2, 3 |
| E5-2a | `resolve_for`, `screen_camera_in`, `clip_scissor_in`, `build_frame_on` | 4 |
| E5-2b | `SpriteRenderer`, `Composer` and `Capturer` `set_screen`, wired through plan and legacy branches | 5 |
| E5-3 | Transition parameters and shader, reference, `virtual_px` | 6 |
| E5-4 | `UiEnv::screen`; layout frames, world anchors, tooltips, scrim, `on_screen`, touch target | 7 |
| E5-5a | Runtime mappers' `set_screen`, `window_size`, `screen_insets`, `SafeArea::rect_in` | 8 |
| E5-5b | The runner wires it: placement for the window and iOS, composer, safe area, `DrawCtx::screen`, UI env, window size and minimum, Controls panel closed and `Shell` refused off `LANDSCAPE` | 8b |
| E5-6 | Runtime overlays | 9 |
| E5-7 | `Screenshots`, `game-capture`, F9 and the agent | 10, 10b |
| E5-8 | Web player placement and CSS insets | 11 |
| E5-9 | Portrait sample, goldens, guide section | 12 |

E5-2a to E5-4 need only E5-1 (E5-2b needs E5-2a); E5-5a needs E5-1; E5-5b needs E5-2b, E5-4 and E5-5a; E5-6 and E5-7 need E5-5b; E5-8 needs E5-2b and E5-4; E5-9 needs all. The determinism safe list covers `game`, `render`, `app` and `web`; `ui`, `runtime`, `agent` and `samples` run the determinism check. No new crate, member or dependency.

## Decisions

Recorded 2026-12-12 under the adversarial review rule (no owner sign-off for contracts): the three open questions in the design are taken as recommended (no scrim over the bleed, no default from `ORIENTATION`, no portrait theme).

Approved by the third adversarial review on 2026-12-12, whose three non-blocking notes (headless helpers for test 8b, clip mapping only for the screen job, the frame computed per draw) are folded in. Revised twice after adversarial reviews (the second: the bleed scissor and `Pass::Screen` rect, `Shell` refused off landscape, a red test for E5-5b, capture tests in `app`, `virtual_px`'s output, the exact camera centre, and the two host changes landscape games see); the first (seam entry points for every test, legacy frame building, overlay and touch-pad formulas, landscape-only `game::Ui` and Controls panel, bleed camera and clip formulas, transition rows, web phone test and module, capture sizes, inset order, world anchors).
