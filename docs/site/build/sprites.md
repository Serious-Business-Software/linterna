---
title: "Sprites"
weight: 90
description: "Pack images and Aseprite files into an atlas with cargo xtask assets, and draw sprites and animation clips from the generated sprites.rs."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers getting images into a game and drawing them. List your images in an `assets.json` in the game crate's folder and run `cargo xtask assets <game>` (the crate's folder name under `crates/`, or the path of a crate folder). It packs only that game's images into an atlas (`packed/page-0.png` and more pages if needed, each page at most 2048 by 2048 pixels, with 1 pixel of padding between frames) and writes a `src/sprites.rs` with one `SpriteId` constant per image, named in upper case (`sprites::HERO`). Add `pub mod sprites;` to your crate. A crate that depends on `linterna` gets a table that imports through the facade. A game for a [black and white handheld](../platforms/one-bit-handhelds.md) gets its black and white pages as `page-N.bits`.

An image name in `assets.json` must be a lowercase identifier (letters, digits and `_`, starting with a letter) and cannot be `atlas`. A PNG can be 8 or 16 bit, grey, RGB or palette, with or without alpha. A plain path is one frame. For a sheet, give `"frame"` with the size of one frame; the sheet is cut into frames row by row, and its size must divide evenly or the command fails. `crates/samples` is a working example: its art was drawn with a pixel-art tool, exported as horizontal sprite sheets of 16 by 16 frames, and listed like this:

```json
{
  "images": {
    "dirt": "art/dirt.png",
    "hero": { "path": "art/hero.png", "frame": [16, 16] }
  }
}
```

Draw an image with `DrawItem::Sprite`, giving its `SpriteId`, which `frame` of it to show (counted past the last frame it wraps round), `tint` (`Color::White` keeps the colours, `Color::Clear` hides it; the tint multiplies the sprite's colours, so it can only darken them, and it may be any `Color`, custom ones included, see [Colour and see-through shapes](colour-and-alpha.md)), `flip_x` and a `layer`. `SpriteId::size(frame)` gives a frame's size in pixels.

Three related items take the same fields. `DrawItem::SpriteRect` draws only a `source` rectangle of the frame. `DrawItem::SpriteEx` adds `angle`, a `scale` on each axis and `flip_y`, with `half` the size before the turn. `DrawItem::Mesh { origin, sprite, frame, points, uvs, indices, tint, layer }` draws a triangle mesh textured from a frame (`indices` is a `Vec<u16>` and `tint` an `Rgba`); materials do not apply to it, and it is what skeletal animation draws (see [Skeletal animation](skeletal-animation.md)).

To flash a sprite a solid colour (a hit flash), push it with `DrawList::push_flashed(space, id, snap, item, Rgba)`, which works on `Sprite`, `SpriteRect` and `SpriteEx`. Alpha 0 means no flash. For a sprite with a [material](split-screen-and-shaders.md), `DrawList::push_material_flashed(space, id, snap, item, material, Rgba)` flashes what the material returns.

A repack rewrites only files whose pixels or text changed, so committing after it never picks up another game's files. `cargo xtask assets --all` repacks every game in the workspace, and `cargo xtask assets --check` reports any game whose packed files are out of date and fails if there is one. Run with no game name and no flag, the command refuses to write, so one game's repack cannot touch another's.

## Animation clips from a list of images

An `assets.json` can also hold a `clips` section that strings images together:

```json
{
  "images": { "walk_a": "art/walk_a.png", "walk_b": "art/walk_b.png" },
  "clips": { "walk": { "frames": ["walk_a", "walk_b"], "ticks_per_frame": 6, "playback": "loop" } }
}
```

`playback` is `loop`, `once` or `ping_pong`. This writes `sprites::clip_walk()`, which returns a `linterna::game::Clip` of frame 0 of each listed image. Clip names must be lowercase identifiers, a clip needs at least one frame, and `ticks_per_frame` must be above 0.

## Aseprite files

`assets.json` can list an `.aseprite` or `.ase` file in place of a PNG, with no `"frame"` size (giving one is an error): the file's own frames are packed, each flattened the way Aseprite shows it (visible layers only, with layer and cel opacity), and each tag becomes a clip named after the image and the tag, lowercased, with anything but letters and digits made `_`. A forward tag loops, a reverse tag loops backwards, a ping-pong tag bounces (ping-pong reverse starts from its last frame), and a forward or reverse tag set to repeat once plays once. Every frame keeps the duration you gave it in Aseprite. A file without tags gets one looping clip of all its frames, named after the image. Only Aseprite's normal blend mode is supported; a visible layer using another one is an error that names the layer, as is a file that is truncated or damaged. Two tags that make the same clip name, or a tag clip with the same name as a clip in the `clips` section, are also errors.

```json
{ "images": { "hero": "art/hero.aseprite" } }
```

To pick layers, give the image as an object: `{ "path": "art/stage.aseprite", "layers": ["mid"] }` draws only the named layers (even ones hidden in the file; a named group draws its visible layers), and `{ "path": "art/hero.aseprite", "hide_layers": ["guide", "sketch"] }` draws the visible layers but those (a named group is left out whole). Name one of the two; a name no layer has is an error that lists the file's layers. Only an Aseprite file can use `layers` or `hide_layers`.

## Normal maps

A sprite can have a normal map, which lets lights shade its relief (see [Normal maps and shadows](normal-maps-and-shadows.md)). For a PNG, give the image as an object with `normal`: `{ "path": "art/wall.png", "frame": [16, 16], "normal": "art/wall_n.png" }`. The normal map must be the same size as the image. For an Aseprite file, list the layers that hold the normals in `normal_layers`; the colour image leaves them out, and a layer named in both `layers` and `normal_layers` is an error. With `normal_layers`, `layers` and `hide_layers` may both be left out. An Aseprite file given `normal` (the PNG form) is an error. The map is packed as `name#normal` with no constant of its own, and `Atlas::normal_of(sprite)` finds it only when its frame count matches the sprite's.

With tags `walk` and `Hit Back` in `hero.aseprite`, `cargo xtask assets <game>` writes `sprites::clip_hero_walk` and `sprites::clip_hero_hit_back`. They take your game's tick rate, because Aseprite times frames in milliseconds and the clip turns them into ticks without drifting (each frame ends at its running total of milliseconds rounded to the nearest tick, and no frame gets fewer than one tick):

```rust,fragment
let walk = sprites::clip_hero_walk(Self::TICK_RATE);
// `sprite_frame_at` takes the ticks since the clip started and gives the sprite and which of its frames to draw.
let (sprite, frame) = walk.sprite_frame_at(state.tick - state.walk_started);
out.push(
    20,
    true,
    DrawItem::Sprite {
        center: state.hero,
        half: Vec2Fx::new(Fx::from_int(1), Fx::from_int(1)),
        sprite,
        frame,
        flip_x: false,
        tint: Color::White,
        layer: 1,
    },
);
```

A `Clip` also has `finished(ticks)` (true once a `once` clip has played through; it then holds its last frame) and `frame_index_changed(prev, now)` for reacting to a new frame, such as a footstep.

Save the file in Aseprite and run `cargo xtask assets <game>` again to pick up the change. Art is built into the game, so by default it does not reload while it runs.

## Reload art while the game runs

In a debug build on desktop, point the game at its crate folder and the window reloads packed pages and sounds as they change:

```rust,fragment
linterna::play::<Hero>(HeroConfig::default())
    .asset_dir(env!("CARGO_MANIFEST_DIR"))
    .run()
```

With `asset_dir` set, `packed/page-N.png` (the atlas pages `cargo xtask assets` writes) and the named sound files are reloaded when they change, so repack and the new art appears. A frame that changes size needs a rebuild. Release builds, the web, iOS and Android do not reload.
