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

// render
impl Composer { fn set_screen(&mut self, setup: ScreenSetup); }        // from the next frame; insets in output pixels
impl Capturer { fn set_screen(&mut self, setup: ScreenSetup); }
impl SpriteRenderer { fn set_screen(&mut self, setup: ScreenSetup); }  // the legacy draw_frame path
fn screen_camera_in(setup: &ScreenSetup, area: [u32; 2]) -> (Camera, [u32; 4]);   // camera and viewport, rule 5

// ui
struct UiEnv { /* ... */ pub screen: Screen }   // headless(): LANDSCAPE
// agent: DynSession gains fn screen(&self) -> Screen.
// web: fn css_insets(left: f64, top: f64, right: f64, bottom: f64, device_pixel_ratio: f64) -> [u32; 4];
```

`SCREEN_SIZE`, `ui::SCREEN`, `render::frame::letterbox` and `screen_camera()` stay, documented as the `LANDSCAPE` values; nothing in the engine reads them for a game's screen after this contract lands.

## Fixed rules

1. **Placement.** All arithmetic is in `u64` with floor division unless stated. Let `[W, H]` be the drawable, `[l, t, r, b]` the insets and `[fw, fh]` the screen size. The region is `[0, 0, W, H]` for `Output`, and `[l, t, W - l - r, H - t - b]` for `Safe`, each length saturating at 0 (an inset larger than the drawable leaves an empty region at the inset's edge, its x or y clamped to at most `W` or `H`). In a region `[rx, ry, rw, rh]`: if `rw * fh <= rh * fw` then `bw = rw`, `bh = rw * fh / fw`, else `bh = rh`, `bw = rh * fw / fh`. `x = rx + (rw - bw) / 2`. `y = ry + (rh - bh) / 2`, except that with `BottomOnPhones` and `phone` it is `ry + rh - bh`. `rect = [x, y, bw, bh]`. For `LANDSCAPE` this equals `render::frame::letterbox([W, H])` for every size.
2. **What `place` reports.** `view`: when `bw` or `bh` is 0 it is `frame_view()`; else `left = -ceil(x * fw / bw)`, `top = -ceil(y * fh / bh)`, `right = ceil((W - x) * fw / bw)`, `bottom = ceil((H - y) * fh / bh)`, as `i32` saturating. `safe`: for `Safe` it is zero; for `Output` each side is `ceil(inside * virtual_len / box_len)` where `inside` is the part of that side's inset that lies over the frame (clamped to `0..=box_len`) and `box_len` the frame's length on that axis (at least 1), as `u16` saturating; for `LANDSCAPE` this equals today's `runtime::platform::safe_area` for every size and inset.
3. **Points.** With `[mw, mh] = min_points`, `points(pt) = ceil(pt * max(fw * mh, fh * mw) / (mw * mh))`, saturating at `u16::MAX`. `PORTRAIT.points(44) == 100`, `PORTRAIT.points(16) == 37`; `PORTRAIT.touch_target == PORTRAIT.points(44)`. A host has a too-small window when `fits(safe_points)` is false.
4. **Not state.** `Game::SCREEN`, `ScreenSetup`, `Placement` and `DrawCtx::screen` never reach `tick`, a hash, a replay or `Session`. The pointer is recorded in the game's virtual pixels, so the screen's size decides the range of recorded pointer positions; the placement decides only how device pixels map onto them.
5. **Drawing.** Every path that draws a game (the window, iOS, the web player, `Screenshots`, `game-capture`, F9 reports, the agent's `capture`) calls `set_screen` with `ScreenSetup { screen: G::SCREEN, .. }` before its first frame; a path that never calls it draws `LANDSCAPE` as today. The screen pass's camera covers the screen's virtual pixels (`[0, 0, fw, fh]` centred on `[fw / 2, fh / 2]`). Without bleed the screen viewport and scissor are `rect`, as the letterbox is today. With bleed the viewport and scissor are the whole area and the camera maps output pixel `p` of the area to virtual `(p - x) * fw / bw` across and `(p - y) * fh / bh` down, so it covers `view` (its centre and half extents computed in `f64` from the integers and narrowed once). A clip maps through `rect` by render rule 5's edge rule; without bleed it is clamped to the frame (as today), with bleed to the area. Under `Resolution::Fixed` with a scene-sized HUD the setup is `scaled(output, hud)`.
6. **Post passes.** For `LANDSCAPE` the transition cover and `LnFrame::virtual_px` are unchanged. For any other screen the composer fills the transition's third parameter row with the frame `rect` in the pass's pixels and its fourth with `[fw, fh, 0, 0]`; the shader and its reference then place pixel `p` at virtual `(p - rect.xy) * size / rect.zw`, with the wipe bounds the area's corners in virtual pixels, and the iris centre clamped to `-fw..=2fw` by `-fh..=2fh`. `virtual_px` is `bh / fh`.
7. **Pointer and touch.** Every host maps a drawable pixel to Q16 virtual pixels by today's formulas with the letterbox replaced by `place(..).rect` and `SCREEN_SIZE` by the screen size; a pixel outside `rect` lands outside `0..fw` by `0..fh` (the bleed included), as the bars do today. `LANDSCAPE` gives byte-identical recorded inputs.
8. **Safe area and view.** Hosts set `Platform::safe_area` to `place(..).safe` and `DrawCtx::screen` to `Some(place(..).view)` whenever they know the drawable; headless paths set `Some(view)` for their capture size. With `Safe` fit the whole frame is safe, so `Frame::Safe` equals `Frame::Screen`.
9. **Host inputs.** Desktop: no insets, not a phone. iOS: the window's safe-area insets (today's reading) in drawable pixels, a phone. Web: `css_insets` of the computed `env(safe-area-inset-*)` of a fixed probe element, CSS pixels times the device pixel ratio, each rounded up; a phone when `Platform::mobile`. Headless: no insets, not a phone, unless the caller's setup says otherwise. Every host re-places on every resize and insets change.
10. **Android requirements (E2).** The Android host feeds `place` the drawable in pixels and, per edge, the maximum of the system bars, the display cutout and (with gesture navigation) the system-gesture insets, from `WindowInsets` on every insets change; it is a phone; it maps touches by rule 7; it converts dp with the display density for `fits`; it locks to `Game::ORIENTATION`; and it passes the same conformance tests 1, 5 and 7 through its own event path.
11. **Window size.** A desktop window opens at `size * min(1, 1280 / fw, 720 / fh)` logical pixels, each side rounded to the nearest whole pixel: 1280 by 720 for `LANDSCAPE`, 405 by 720 for `PORTRAIT`.
12. **UI toolkit.** Layout uses `env.screen.size` wherever it used `[1280, 720]`: `Frame::Screen` is `[0, 0, fw, fh]`, `Frame::Safe` the screen inset by `env.safe_area`, a world point maps to `x = fw / 2 + dx * (fh / 2) / half_height`, `y = fh / 2 - dy * (fh / 2) / half_height` (each floored), tooltips and world panels stay inside the safe area of that screen, the modal scrim covers `[0, 0, fw, fh]`, and a pointer is on the screen when it lies in `0..fw` by `0..fh`. Touch hit areas grow to at least `env.screen.touch_target` square (rule 10 of the UI contract, which said 48). With `LANDSCAPE` every layout, draw list, hit and recorded action is byte-identical.
13. **Host overlays.** Toasts and captions centre on and keep inside the game's screen and its safe area; the Controls panel centres on the screen; on-screen touch controls place their stick and buttons by the screen's size (stick at the left quarter, buttons at the right, both in the bottom third). With `LANDSCAPE` their draw lists are byte-identical.
14. **Captures.** `game-capture` without `--size` captures at the screen's size; `Screenshots` and the agent use `G::SCREEN`. The agent's `ui` command lays out with `env.screen = G::SCREEN`.

## Error behavior

| Situation | Result | Report |
| --- | --- | --- |
| `Screen::new` with a side of 0 or over 4096 | Panic; a compile error when used in a const | The panic message names the side |
| Insets larger than the drawable | An empty region; the frame has zero size; nothing on the screen is drawn and every pointer lands outside | None |
| Drawable of zero size | `rect` zero, `view` the frame | None |
| A host that never calls `set_screen` | Draws `LANDSCAPE` | None |

No path panics on any drawable, inset or pointer value.

## Comparison classes

As in the UI contract: **Exact** for CPU outputs and same-adapter captures (every `LANDSCAPE` comparison against the parent is Exact), **Near** for goldens across adapters.

## Conformance gate

Each test lands in a new file, red first, and is frozen from then on.

| # | Test | Asserts | Class | Step |
| --- | --- | --- | --- | --- |
| 1 | `game/tests/screens_place_exactly.rs` | Rules 1 and 2 against hand-computed vectors: `PORTRAIT` on 1179 by 2556 with insets (59 and 34 points at 3x), 750 by 1334, 320 by 568 at 2x, a wide desktop window, an empty region; `LANDSCAPE` equals `letterbox` and the old safe-area function over a sweep of sizes and insets; bottom on phones, centre otherwise; `view` and `safe` | CPU, Exact | E5-1 |
| 2 | `game/tests/points_convert_at_the_smallest_screen.rs` | Rule 3: `points(44) == 100`, `points(16) == 37` for `PORTRAIT`, `LANDSCAPE` values, rounding up, saturation, `fits` at the edges, builders, `new` panics | CPU, Exact | E5-1 |
| 3 | `game/tests/games_choose_their_screen.rs` | `Game::SCREEN` defaults to `LANDSCAPE`; `Shell` forwards it; `DrawCtx::plain().screen` is `None` | CPU, Exact | E5-1 |
| 4 | `render/tests/screen_pass_follows_the_placement.rs` | The resolved plan's `Pass::Screen` rect for `PORTRAIT` with insets and phone, under native and fixed resolution; `screen_camera_in` with and without bleed; clip scissors through the frame | CPU, Exact | E5-2 |
| 5 | `render/tests/portrait_screens_draw_in_their_frame.rs` | A `PORTRAIT` draw list of fills at the frame's corners and one past its top: without bleed the outside item is cut, with bleed it shows in the bar; edges land on the placed pixels; a `LANDSCAPE` setup draws byte-identical to no setup | SW, Exact | E5-2 |
| 6 | `render/tests/transition_covers_the_portrait_frame.rs` | Rule 6: each shape on a `PORTRAIT` placement against the CPU reference (Near); full coverage covers bars and frame; `virtual_px`; `LANDSCAPE` unchanged | SW, Near | E5-3 |
| 7 | `ui/tests/portrait_layout_places_on_the_game_screen.rs` | Rule 12: nine anchors on screen and safe frames of `PORTRAIT`, world points, tooltip clamp, scrim, `on_screen`, touch areas of 100 clipped from neighbours; `LANDSCAPE` env equals the headless layout | CPU, Exact | E5-4 |
| 8 | `runtime/tests/pointer_maps_through_the_placement.rs` | Rule 7 for the mouse, gestures, UI feed and touch pad on `PORTRAIT` (phone with insets, desktop window); bleed pixels land outside; `LANDSCAPE` byte-identical; rule 11's window size; rule 8's safe area | CPU, Exact | E5-5 |
| 9 | `runtime/tests/overlays_follow_the_screen.rs` | Rule 13 on `PORTRAIT` and `LANDSCAPE` | CPU, Exact | E5-6 |
| 10 | `agent/tests/agents_lay_out_portrait_games.rs` | Rule 14: the `ui` command for a portrait fixture lays out on 720 by 1280; capture size; `game-capture` default size | CPU, Exact | E5-7 |
| 11 | `web/tests/css_insets_become_drawable_pixels.rs` | Rule 9's `css_insets`: rounding up, ratio, negative and non-finite values as 0 | CPU, Exact | E5-8 |
| 12 | `samples/tests/portrait_ui_matches_goldens.rs` | A portrait sample (title menu, HUD with a pause button in the top corner, settings modal) captured headless at 720 by 1280, at 1179 by 2556 with phone insets (bleed backdrop above the bottom-aligned frame) and at 1280 by 720 desktop (centred); every tap target at least `points(44)` and outside `points(16)` of the frame's edges | SW, Near; CPU for the sizes | E5-9 |

## Steps and landing order

One lane, in order, each step at most 300 changed lines of non-test source (the sample in E5-9 may take 600 as a game crate):

| Step | Content | Tests |
| --- | --- | --- |
| E5-1 | `game::screen`, `Game::SCREEN`, `Shell` forwarding, `DrawCtx::screen`, prelude name | 1, 2, 3 |
| E5-2 | Composer, capturer and legacy renderer `set_screen`; plan screen rect; screen camera and bleed viewport; clip scissor | 4, 5 |
| E5-3 | Transition parameters and shader, reference, `virtual_px` | 6 |
| E5-4 | `UiEnv::screen`; layout frames, world anchors, tooltips, scrim, `on_screen`, touch target | 7 |
| E5-5 | Runtime: placement for the window and iOS, pointer and touch mapping, safe area, `DrawCtx::screen`, window size | 8 |
| E5-6 | Runtime overlays | 9 |
| E5-7 | `Screenshots`, `game-capture`, F9 and the agent | 10 |
| E5-8 | Web player placement and CSS insets | 11 |
| E5-9 | Portrait sample, goldens, guide section | 12 |

E5-2 to E5-4 need only E5-1; E5-5 needs E5-2 and E5-4; E5-6 and E5-7 need E5-5; E5-8 needs E5-2 and E5-4; E5-9 needs all. The determinism safe list covers `game`, `render`, `app` and `web`; `ui`, `runtime`, `agent` and `samples` run the determinism check. No new crate, member or dependency.

## Decisions

Recorded 2026-12-12 under the adversarial review rule (no owner sign-off for contracts): the three open questions in the design are taken as recommended (no scrim over the bleed, no default from `ORIENTATION`, no portrait theme).
