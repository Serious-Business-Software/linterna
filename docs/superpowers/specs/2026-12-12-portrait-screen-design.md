# Portrait screen space and UI layout (E5) design

## Why

`Space::Screen` is a fixed 1280 by 720 virtual screen, letterboxed into the drawable. The UI toolkit lays out on that screen, the host overlays (toasts, captions, the Controls panel, on-screen touch controls) draw on it, and every host maps the pointer through the same 16:9 letterbox. A portrait game on a phone therefore gets a small landscape strip in the middle of the screen. Garland works around this by drawing its HUD in world units against `SafeView`, which means hand-placing every menu and losing the toolkit. a portrait game (spec section 4 and the E5 row of section 10) needs more: a fixed portrait frame that is the same size and shape on every device (so replays and the daily run are identical), scaled uniformly into the safe area, sitting on the bottom of the safe area on tall phones, centred on desktops and the web, with the space above it showing decoration only, and a defined conversion from points to frame units so the 44 point target size and the 16 point edge band can be checked in tests.

## What changes, in plain words

1. **A game chooses its screen.** A new associated constant `Game::SCREEN: Screen` gives the virtual screen's size and how hosts place it. It defaults to `Screen::LANDSCAPE`, which is exactly today's 1280 by 720 letterboxed screen, so every existing game draws, hashes and replays byte for byte as before. `Screen::PORTRAIT` is 720 by 1280. A game may also pick another size with `Screen::new(w, h)` and adjust the placement fields.
2. **One placement rule, used by every host.** `Screen::place(drawable, insets, phone)` computes, in whole output pixels, where the frame goes, plus what the visible output covers in virtual units and the safe area left inside the frame. Every path that draws or reads the pointer uses it: the window, iOS, the web player, headless captures, `game-capture`, F9 reports and the agent. For `LANDSCAPE` it equals today's `letterbox` and `runtime::platform::safe_area` exactly.
3. **Fit to the output or to the safe area.** `ScreenFit::Output` (today) letterboxes into the whole drawable and reports the device's insets as a safe area inside the frame. `ScreenFit::Safe` letterboxes into the drawable minus the insets, so the whole frame is safe and the frame is scaled by the smaller of the safe area's width and height ratios, as a portrait game requires. `PORTRAIT` uses `Safe`.
4. **Bottom on phones.** `ScreenAlign::Center` centres the frame in its region; `ScreenAlign::BottomOnPhones` puts it on the bottom edge of its region on a phone or tablet and centres it elsewhere. `PORTRAIT` uses `BottomOnPhones`, so the reach zone stays near the thumb and a desktop window or browser shows the frame centred with the background on both sides.
5. **Bleed for decoration.** With `bleed` on, screen items are not cut at the frame's edge: virtual coordinates continue past it into the bars, and the game learns, through `DrawCtx::screen`, the rectangle in virtual units that the output shows. A portrait game extends its backdrop over that rectangle and keeps everything it uses inside `0..w` by `0..h`. With `bleed` off (the default, and `LANDSCAPE`), screen items are cut at the frame exactly as today.
6. **Points to frame units.** `Screen::min_points` is the smallest safe area, in points or dp, the game supports (`PORTRAIT`: 320 by 568, a portrait game's minimum). A frame unit is never larger on screen than at that minimum, so `Screen::points(pt)` (the frame units that are at least `pt` points on every supported screen) is `ceil(pt * max(w / min_w, h / min_h))`. For `PORTRAIT` 44 points is 100 units and 16 points is 37. `Screen::fits(safe_points)` tells a host whether a window is too small, for E1's "make the window bigger" cover.
7. **The UI toolkit follows the screen.** `UiEnv` gains `screen: Screen` (default `LANDSCAPE`). Layout places `Frame::Screen` and `Frame::Safe` on the game's screen, world anchors map onto it, tooltips and the scrim use it, and rule 10's touch hit area grows to `screen.touch_target` (48 for `LANDSCAPE`, unchanged; `PORTRAIT` 100, which is 44 points on the smallest supported phone). Every runner, the agent's `ui` command and captures fill it from `G::SCREEN`.
8. **Host overlays follow the screen.** Toasts, captions, the Controls panel and the touch-pad controls lay out on the game's screen size instead of 1280 by 720.
9. **Post passes follow the frame.** The transition cover (QW-5) and `LnFrame::virtual_px` use the placed frame for non-default screens; `LANDSCAPE` keeps today's formulas, so existing pixels are unchanged.

## Safe areas per host

| Host | Insets fed to `place` | Phone |
| --- | --- | --- |
| Desktop window | none | no |
| iOS | the window's safe-area insets (as today, from inner and outer positions), in drawable pixels | yes |
| Web | CSS `env(safe-area-inset-*)` read from a probe element, in device pixels; pages set `viewport-fit=cover` | `Platform::mobile` (coarse primary pointer) |
| Headless captures, F9, agent | none, unless the caller passes insets | the caller's platform, default no |
| Android (E2, requirements only) | per edge, the maximum of the system bars, the display cutout and, with gesture navigation, the system-gesture insets, in drawable pixels; re-placed on every insets change | yes |

The safe area a game sees in `Platform::safe_area` is `place(..).safe`: insets inside the frame for `Output`, and zero for `Safe` (the whole frame is safe).

## Alternatives considered

- **Keep 1280 by 720 and rotate.** Drawing a landscape screen rotated by 90 degrees keeps one size but makes every coordinate, text layout and pointer conversion awkward, and does not let a game choose a frame shape. Rejected.
- **Make the screen size the drawable's size (responsive layout).** The UI toolkit could lay out to any size, but the simulation would then see device-dependent pointer coordinates and frame-relative positions, breaking a portrait game's requirement that the frame is identical everywhere. Rejected; the virtual screen stays fixed per game and only its placement varies.
- **Carry the screen on every `DrawList`.** Every path would pick it up automatically, but it is a per-game constant, not per-frame data, and the list is game-built. A setter on the composer and capturer, filled from `G::SCREEN` by the host, is clearer.
- **Fit the world camera into the frame too.** Useful for games that draw play in world units inside a fixed frame, but a large renderer change. Portrait games draw play in `Space::Screen`, which supports every item kind; world-in-frame is left for later.
- **Points from the device's real scale.** Converting with the current device's points per unit would make target sizes device dependent; tests need a fixed number. The minimum-screen rule gives one number that holds everywhere.

## Risks

- The many places that read `SCREEN_SIZE` (render, runtime input, overlays, UI). Mitigation: each is replaced by the game's screen in its own step, and a test checks that `LANDSCAPE` gives byte-identical results to the parent for every registered game.
- Rounding between the integer placement and the float camera. Mitigation: with bleed off the screen pass keeps an integer viewport equal to the placed rectangle (as today); with bleed on the camera is derived from the same integers, and tests compare pointer mapping and drawn pixels at the frame's edges.
- E4 touches the same runner files. Mitigation: small local edits; whichever lands second rebases.

## Open questions, with recommendations

1. Should the modal scrim cover the bleed too? Recommended: no. The UI lives in the frame; the bleed is the game's decoration. A game can dim its own backdrop.
2. Should `Game::SCREEN` default from `Game::ORIENTATION`? Recommended: no. Garland is portrait and draws some items in screen space; a derived default would change its pixels. Portrait games set both.
3. Should the default theme get portrait metrics? Recommended: no. At 720 by 1280 on a 375 point phone a virtual pixel is about 0.52 points, close to landscape on a phone held sideways, so the default theme reads at about the same size. Games tune their own theme.
