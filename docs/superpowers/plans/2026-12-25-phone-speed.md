# Phone speed

Lane C of the [phone roadmap](2026-12-25-phone-roadmap.md): measure 3D on a real phone, draw less when the phone is hot or saving power, and use 120 Hz screens. Steps PS-1 to PS-5 (GPU time, heat and power state, the speed test and the `phone_speed` app) are built; this plan covers the rest.

## Rules

- Everything here is presentation. A tick, an input, a hash and a replay never see heat, power saving, the detail level or the frame rate. A game can say what it wants drawn from its own state; it can never read back what was drawn.
- With no phone involved nothing changes: desktop, browsers, captures and golden images draw as they do today unless the game asks for less.
- Every number that a phone measurement could change is a constant in one file, `crates/runtime/src/drawing.rs`, or in the table of levels beside the 3D renderer.

## What costs what

Measured offscreen on an Apple M4 Pro at 2622 by 1206 pixels, GPU median per frame. **These are a Mac's numbers.** They say which parts matter relative to each other on an Apple GPU, not how fast a phone is.

| Courtyard scene | GPU ms | Saved |
| --- | --- | --- |
| as it is | 0.77 | |
| no shadows | 0.74 | 4% |
| no glow or smoothing | 0.50 | 35% |
| 75% of the pixels a side | 0.51 | 34% |
| 50% of the pixels a side | 0.38 | 51% |

So pixels and glow are worth lowering and shadows are not worth losing. A smaller shadow map is still worth having on a phone for its memory traffic, and it is hardly visible.

## Detail levels

A new `game::render::Detail`, separate from `Quality` (which keeps its promise to change only bloom and the size cap). It changes only the 3D picture. 2D, text, controls and the interface always draw at the screen's own pixels.

| Level | 3D pixels a side | Shadow map | Glow |
| --- | --- | --- | --- |
| `Full` | 100% | 2048 | yes |
| `High` | 85% | 1024 | yes |
| `Medium` | 70% | 1024 | no |
| `Low` | 50% | 512 | no |

Edge smoothing and tone mapping stay on at every level, because without them a smaller picture looks much worse or changes colour. Shadows stay at every level, because a shadow vanishing is the change a player notices most.

How: when the scale is under 100%, the 3D pass and its tone mapping run in a texture of the smaller size, which is then drawn over the scene with linear filtering before any 2D. A game that already draws at `Resolution::Fixed` keeps its own size, since scaling under it would blur pixel art; the shadow map and glow still follow the level.

Also fixed on the way: `Play::quality(Reduced)` never reached the 3D shadow map, which only looked at the render plan.

## When it changes

A pure `Governor` takes the power state and the time that has passed, and gives a level.

- `Cool`, `Warm`: no limit. `Warm` is normal play on a phone.
- `Hot`: down one level, then one more every 15 seconds while it stays hot, no further than `Medium`. Two of these steps are never less than 15 seconds apart, so a state that goes hot, warm, hot takes one step. A phone already at `Low` stays there.
- `Critical`: to `Low` at once.
- Up: one level after 60 seconds in a row under `Hot`, then one more for each further wait. If the phone gets hot again within 5 minutes of going up, the wait doubles, up to 8 minutes. It goes back to 60 seconds once 10 minutes have passed since the last time it went up, with no heat since. So a scene that only just overheats the phone settles on the lower level and does not swing.
- Time in the background counts as time under `Hot` if the phone is under `Hot` when it comes back, so a phone that cooled in a pocket starts at its best.
- Power saving: no better than `High` while it is on, on top of whatever heat asks for. It follows the switch at once both ways, because a player turns it on and off by hand, and it is not part of the heat's waiting.

Lowering detail because frames take too long, on a phone that is cool, is queued. It needs the phone's own numbers, and the GPU clock steps down on a light load, which makes a fast phone look slow.

## What the game and the player control

One new method, `Game::drawing(state) -> Drawing`, with a default, forwarded by `Shell`:

- `detail`: `Auto` (the governor, the default), `AtMost(level)` (a player's "graphics" setting: never better than this, and still lower when hot), or `Always(level)` (never changed; for a game that has measured itself).
- `frame_rate`: `Standard` (the default) or `Fastest`.

It reads the state, so a player's choice made in the game's own menu works like the volume does. `detail` works on every platform, `frame_rate` only on phones. `LINTERNA_DETAIL` (`full`, `high`, `medium`, `low`) and `LINTERNA_FRAME_RATE` (`30`, `60`, `120`) override both for measuring.

## 120 Hz

Ticks stay at the game's rate. The runner already draws between ticks by interpolation, so a 60 tick game gets a new picture for each of 120 frames, half a tick apart. Touch to picture is a little quicker, and nothing else changes.

**Default: 60 on phones.** Drawing twice as often nearly doubles the GPU's work, which means heat, and heat means lower detail. Apple also tells games to use 80 to 120 sparingly. A game that is fast and light asks for `Fastest`.

The limit on reaching each state:

| State | `Standard` | `Fastest` |
| --- | --- | --- |
| Cool, Warm | 60 | the screen's fastest |
| Hot, or saving power | 60 | 60 |
| Critical | 30 | 30 |

The governor keeps the rate as its own limit with three rungs: the fastest, 60, 30. It goes down at once. Each time the detail goes up a level the rate goes up a rung with it, so a phone that was critical stays at 30 while it is still hot, is at 60 a minute after it stops being hot and at its fastest a minute later. Power saving limits it to 60 at once, and lets go at once.

A pure `Pacer` decides when a frame is due. `about_to_wait` runs on every wake (a touch, a timer, an event), so a wake is never taken for a pulse: when no frame is due, the runner goes back to sleep and leaves its clock alone. The pacer also says how to sleep, after a frame and after a wake with nothing due, in place of `idle_flow`.

- **iPhone:** above 60 needs `CADisableMinimumFrameDurationOnPhone` in the app's Info.plist. Both generators (the Xcode project's and the plain app's) write it for a package with `frame-rate = "fastest"` under `[package.metadata.linterna]`, next to `orientation`. The frames are paced by a `CADisplayLink` in `ios_native` with a preferred range (60 to 60, 80 to 120, or 30 to 30). A pulse sets a flag and wakes the event loop, which waits instead of spinning and draws only when the flag is set. The link is used only when the wanted rate is not 60 or the app could go past 60 (the key, or an iPad with a fast screen). Otherwise frames are paced exactly as today. The loop waits no longer than a quarter of a second after the last frame, or after coming back from the background. If no pulse came by then it draws anyway, and from then on paces itself by the clock, until a pulse comes again.
- **Android:** the window is told the rate it is drawn at with `ANativeWindow_setFrameRate` (Android 11 and later, looked up at run time because the engine supports Android 8), which lets the system slow the screen down. Android does not promise to follow it, so the runner also keeps to 60 or 30 by the clock, unless it knows that the screen runs no faster. winit cannot say, so `android_native` asks the display for its rate now and its fastest one. Deadlines are on a fixed grid and a frame up to 2 ms early is taken, so it does not drift against the screen; after a stall the next deadline is the first still ahead, so missed frames are never caught up. The request belongs to the window, so it is made again whenever Android gives the app a new one.
- **Elsewhere:** the screen's own rate, as today.

## Steps

1. PS-6: this plan.
2. PS-7: `Detail` in the renderer.
3. PS-8: `Drawing`, `Game::drawing` and the governor, all pure.
4. PS-9: the runner and the browser player use the detail, and the speed test reports it.
5. PS-10: the pure `Pacer`, used by the runner on phones, and the speed test counts dropped frames against the rate asked for.
6. PS-11: Android's rate request.
7. PS-12: the iPhone's display link.
8. PS-13: the Info.plist key, in both generators.
9. PS-14: measure again, and the docs.

## Not known until a phone is measured

Whether `Full` holds 60 on an iPhone 17 Pro and on older phones; how much each level saves there; whether 15 and 60 seconds suit how fast a phone heats and cools; and whether iOS gives 120 when asked. Android has no test device here.

Measured later: an iPhone 17 Pro holds 60 and 120 at `Full` (`docs/speed-test.md`). The link once went quiet there, so PS-15 cut the quarter of a second above to three frames.

## Review

A fresh reviewer went through this plan twice on 2026-12-25 and found 11 problems, then 4. All are taken into the text above.
