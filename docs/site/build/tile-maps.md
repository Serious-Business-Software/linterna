---
title: "Tile maps from a sprite sheet"
weight: 190
description: "Draw a tile map from a sprite sheet with world::draw_tile_sprites, including autotiling that picks each tile frame from its neighbours."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers drawing tile maps. `world::draw_tiles` draws a map as coloured squares. To draw it from a sprite sheet, give `world::draw_tile_sprites` the map, the rectangle to draw, a `TileSheet` (the sprite, its layer and the reserved `TileDrawIds`, a block of draw ids for the rectangle you draw), how each tile is drawn and which neighbours join it:

```rust
use linterna::prelude::*;
use linterna::world::{Tile, TileArt, TileCoord, TileDrawIds, TileMap, TileSheet, draw_tile_sprites};

fn draw_map(map: &TileMap, sprite: SpriteId, out: &mut DrawList) {
    let (min, max) = (TileCoord { x: 0, y: 0 }, TileCoord { x: 15, y: 15 });
    // One draw id per tile in the rectangle, starting at 1000.
    let ids = TileDrawIds::new(min, [16, 16], 1000).unwrap();
    let sheet = TileSheet { sprite, layer: 0, ids };
    let art = |t: Tile| match t.id {
        1 => Some(TileArt::Edge(0)),
        2 => Some(TileArt::Frame(16)),
        _ => None,
    };
    draw_tile_sprites(map, min, max, &sheet, art, |a, b| a.id == b.id, out).unwrap();
}
```

`TileArt::Frame(n)` always draws frame `n`; `TileArt::Edge(first)` picks one of sixteen frames from the four neighbours (add 1 for the one above, 2 right, 4 below, 8 left, as seen on screen); `TileArt::Blob(first)` picks one of the 47 blob frames from all eight. `draw_cell_sprites` does the same for any grid of your own, and `tile_frame` gives one cell's frame.

Tile sprites can have normal maps like any sprite, and a map can cast shadows from its solid tiles with `world::draw_tile_occluders`; see [Normal maps and shadows](normal-maps-and-shadows.md).
