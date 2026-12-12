# E5 portrait screen: implementation plan

Builds the [portrait screen contract](../specs/2026-12-12-portrait-screen-contract.md) in the steps of its table, one commit per step on branch `claude/e5-portrait-ui-bb13a8`, each with its LOG entry, its new test file seen red on the parent first, and at most 300 changed lines of non-test source. Public functions that frozen tests call (`render::frame::letterbox`, `screen_camera`, `pipeline::clip_scissor`, `plan::resolve`, `runtime::platform::safe_area`, `ui::SCREEN`, `Screenshots::image`) keep their signatures and behaviour; each gains a screen-aware sibling and the old one becomes the `LANDSCAPE` case of it.

## E5-1 `game::screen`

- `crates/game/src/screen.rs`: the types, `place`, `points`, `fits`, `ScreenSetup::{place, scaled}`.
- `Game::SCREEN` (default `LANDSCAPE`), `Shell` forwarding, `DrawCtx::screen` (`None` in `plain()` and in the runner's literals), crate-root re-exports, `linterna::prelude::Screen`.
- Tests 1 to 3 in `crates/game/tests`. Red: the names do not exist on the parent.

## E5-2 Renderer placement

- `render::frame::screen_camera_in(setup, area)`: without bleed, the frame camera and `place(area).rect`; with bleed, the camera over `place(area).view` mapped exactly to the area, and the whole area as viewport.
- `pipeline::clip_scissor_in(clip, frame_rect, size, bounds)`; `clip_scissor` calls it with the landscape values.
- `SpriteRenderer::set_screen`, used by `draw_frame` and `record_batches` (screen viewport from the setup, clip scissor through the frame rect).
- `plan::resolve_in(plan, out, caps, quality, setup)`; `resolve` passes the default setup. `Pass::Screen { rect }` is the setup's placement in the HUD target, insets scaled with `scaled(out, hud)` when the HUD is scene-sized.
- `Composer::set_screen` and `Capturer::set_screen` store the setup and use `resolve_in` and `screen_camera_in`.
- Tests 4 (CPU) and 5 (SW, Metal locally, lavapipe on the gate).

## E5-3 Post passes

- `post::mod`: the transition's centre clamp from the setup's size; the composer fills rows 2 and 3 for non-landscape screens.
- `transition.wgsl` and `post::reference::transition`: when row 2's width is positive, place pixels through the frame; otherwise the old path.
- `LnFrame::virtual_px` from the frame height for non-landscape screens (`frame_uniforms_in`).
- Test 6 (SW Near against the CPU reference).

## E5-4 UI toolkit

- `UiEnv::screen`; `layout/place.rs`, `layout/hit.rs` (touch target), `input.rs` (`on_screen` takes the screen), `draw.rs` (scrim) and `draw/overlay.rs` (tooltip clamp) read it.
- Test 7.

## E5-5 Runtime placement

- `runtime::platform::safe_area_in` and a `ScreenSetup` kept by the runner from `G::SCREEN`, the drawable and the insets (iOS) or none (desktop); `phone` from `Platform::mobile`.
- `input_state`, `input/gestures`, `ui_feed` and `input/touch_pad` map through `place(..).rect` and the screen size (each gets the setup or the screen alongside its viewport).
- `Composer::set_screen` on every resize and insets change; `DrawCtx::screen = Some(view)`; the UI env's `screen`; the window's starting size by rule 11.
- Test 8.

## E5-6 Overlays

- `toast.rs`, `captions.rs`, `input/panel.rs` and `input/touch_pad.rs` take the screen size.
- Test 9.

## E5-7 Captures and the agent

- `Screenshots` (`set_screen` on its capturer from `G::SCREEN`, `DrawCtx::screen` for the capture size), `game-capture` default size, F9 reports, the agent's `DynSession::screen`, `ui` command env and `capture`.
- Test 10.

## E5-8 Web player

- `web::css_insets`, a probe element read on resize, the player's `ScreenSetup` from `G::SCREEN`, its input mapping and its UI env.
- Test 11 (pure function, CPU); the browser path is checked locally headless.

## E5-9 Portrait sample and goldens

- `crates/samples/src/portrait_menu`: a title menu, a HUD with a pause button in the top corner and a settings modal, on `Screen::PORTRAIT`, with a backdrop drawn over `DrawCtx::screen`.
- Test 12: headless goldens at 720 by 1280, at 1179 by 2556 with phone insets and at 1280 by 720 (Near), plus CPU checks that every target is at least `points(44)` and outside `points(16)` of the frame's edges.
- A guide section in `docs/GUIDE.md`.

## As built

The steps landed as these commits, with E5-2 and E5-5 each split in two to stay under 300 lines: E5-1 `3bd7742f`; E5-2a (pure placement functions, test 4) `a551185f`; E5-2b (the renderer draws the screen, test 5) `3f20fb51`; E5-3 `b430206a`; E5-4 `7902341e`; E5-5a (pointer and touch mappers, test 8) `06372285`; E5-5b (the runner places the screen, test 8b) `966246d7`; E5-6 `13295eef`; E5-7 (captures and the agent, tests 10 and 10b) `66ead229`; E5-8 `da8f5292`; E5-9 `9b382175`. Differences from the list above: the controls panel needed no change (the runner never opens it); the agent's capture still draws with `Game::draw`, so it has no draw context; the web path was not run in a browser; E5-9's sample is `samples::portrait` with a `portrait` bin, its backdrop is drawn past the frame for the bleed rather than over `DrawCtx::screen`, and `Screenshots::set_device` was added so the test can capture as a phone; `samples` gained `render` and `png` as dev-dependencies.

## Verification per step

`cargo fmt --all`, `cargo clippy` on the touched crates with `--all-targets -D warnings`, the step's new test and the touched crates' test suites, one heavy build at a time. The coordinator gates and merges.
