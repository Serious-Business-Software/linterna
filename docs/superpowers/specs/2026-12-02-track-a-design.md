# Track A: sprites and assets, text and UI, the game shell

Status: approved by the owner, 2026-12-02.

## Why

Games on Linterna can have real levels, input, sound and thousands of enemies, but they still look like coloured rectangles, cannot draw a word, and have no title screen, pause, settings or saves. Track A is what turns a mechanic into something that looks and feels like a game you would put on a store page. It must keep what makes Linterna different: every frame is a pure function of the simulation, the same on desktop and in the browser, and an agent can drive and inspect all of it.

## Goals

- Games draw their own images, with animation frames, flips, tints and alpha.
- Games draw text, sharp at any size, the same pixels on desktop and web.
- Games draw a HUD and menus in screen space, independent of the camera.
- Simple UI: labels, buttons, sliders and lists that work with mouse, keyboard and gamepad.
- A game shell: title, playing, paused, settings and save slots, shared by every game instead of rewritten in each.
- Agents see all of it: `state` and `capture` show menus and text like any other frame; UI actions are ordinary recorded inputs, so a replay of a run through menus verifies.

## Non-goals

- A visual editor, a scene graph, or a retained-mode widget toolkit.
- Rich text, right-to-left scripts and complex shaping (ligatures, Arabic, Devanagari). Latin first; the font system must not rule them out later.
- Rotation of sprites (with physics later), lighting, shaders per game.
- Any change to simulation determinism or hashes: drawing never feeds back into game state.

## Approaches considered

1. **Images and fonts as runtime asset files, loaded by path.** Flexible, but the web build then needs fetching, loading states and cache control, and a missing file becomes a runtime error.
2. **Assets compiled into the game, packed at build time (chosen).** Each game lists its images and fonts in an `assets.json` manifest; a build step packs them into texture atlases and a glyph atlas and embeds them with `include_bytes!`. One code path on desktop and web, no missing-file errors at runtime, and the packed result is hashed so captures stay reproducible. Hot reload during development can be added later on top of the same manifest.
3. **Signed distance field (SDF) text.** Sharp at every size from one atlas, but it costs a custom shader path, blurs small sizes and is harder to match bit for bit. Instead, glyphs are rasterized at each pixel size actually used (a small set per game), which is pixel exact and simple.

## Design

### Assets (sprites)

- **Manifest.** `crates/<game>/assets.json` names each image (`"player": "art/player.png"`) with optional frame size for strips (`"frame": [32, 32]`). A game refers to images by name through a generated `SpriteId` table, never by path.
- **Packing.** At build time (a `build.rs` would be a build-time target, which the gate refuses, so it is `cargo xtask assets` writing a committed packed file, verified by the gate to match its inputs): a shelf packer places every frame in one or more 2048x2048 RGBA pages with 1-pixel padding. Output: the pages as PNG plus a small table of rectangles.
- **Drawing.** `DrawItem::Sprite { center, half, sprite: SpriteId, frame: u16, flip_x: bool, tint: Color, layer: i8 }`. Positions stay fixed point. Alpha is blended (premultiplied), replacing today's alpha test for game art; the generated shapes keep working.
- **Order.** Items draw by `layer`, then in list order, so a game controls overlap without sorting itself.

### Text

- **Font.** One bundled open-licence font (OFL) for the engine's default UI text, chosen for legibility at small sizes; games can add their own fonts in the manifest. Rasterized with a pure-Rust rasterizer (`fontdue`, a new crate under the owner's standing approval), so desktop and web produce the same pixels.
- **Glyph atlas.** Glyphs are rasterized per (font, pixel size) the game declares in the manifest (for example 16, 24 and 48 px) at pack time, for the characters the game declares (default: printable ASCII plus Latin-1).
- **Drawing.** `DrawItem::Text { pos, text: TextId or a short inline string, font, size, color, align, layer }`. Layout (line breaks, alignment, measuring) is a pure function in the `game` crate on fixed point metrics, so a game can measure text in its own logic and an agent's `state` can report layout.

### Screen space

- `DrawItem` gains a `space` (`World` or `Screen`). Screen items use a fixed virtual resolution (1280x720, scaled to the window with letterboxing), so HUD layout is the same on every display. This also gives the long-overdue home for scores and labels now drawn with `Number`.

### UI

- **Immediate mode, inside the game's tick.** A small `ui` module in the `game` crate: `ui.button(id, rect, label) -> bool`, `ui.slider(...)`, `ui.list(...)`, with focus and navigation by keyboard and gamepad, and hover and click by the recorded mouse. Because it runs in the tick on recorded inputs, menu navigation replays and verifies exactly, and agents press buttons by sending inputs.
- **Draws through the same `DrawItem`s,** so captures show menus, and `state` can list the visible widgets and which one has focus.

### Game shell

- A `Shell<G: Game>` wrapper that is itself a `Game`: title screen, playing, paused, settings (volume per bus, key and pad bindings, window mode) and save slots. A game opts in by wrapping itself; Pong and Lantern move onto it.
- **Saves** are replay-based: a save is the seed, config and recorded inputs (or a snapshot when the game provides one), written through the runtime to a file on desktop and to `localStorage` on the web. Loading a save replays to the saved tick and checks the hash.
- **Settings** persist the same way, outside the simulation (they never change hashes).

## Order and estimates

1. **Sprites and assets** (about 1 day): manifest, packer, `xtask assets`, blended sprite pipeline, `DrawItem::Sprite`, screen space. Checkpoint: Lantern or Pong redrawn with real art.
2. **Text** (1 to 2 days, in parallel with 1): font, glyph atlas, layout, `DrawItem::Text`. Checkpoint: Pong's score and Lantern's end message drawn in the game, not by the page.
3. **UI and the shell** (1 to 2 days, after 2): widgets, `Shell`, saves and settings, both games moved onto it.

## Constraints

- Everything stays deterministic and hash-stable: new draw items never touch simulation state; existing hashes (Pong `125a5681757a3348` at 3600, Lantern `e8aecd14507a9b7f` at 600) must not move unless a game deliberately changes its state for the shell, and then the change is logged.
- Desktop and web produce identical captures for the same frame; a test compares them.
- New crates (`fontdue`, possibly a packer) are added to the approved list as their own step first.
- No floats in `fixed` or `sim`; rasterizing and packing live in the render and xtask crates.

## Left to the builder

The exact packer algorithm, the default font (OFL, legible at 16 px), the widget visuals, and the save file format details, within the rules above.
