---
title: "Isometric and hex maps"
weight: 200
description: "Isometric and hexagonal tile maps: drawing, picking tiles, depth sorting, hex paths, movement range and line of sight, and importing both from Tiled."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers isometric and hexagonal maps (`linterna::world`). Both keep their cells in an ordinary `TileMap`, so saving, hashing and diffs work as for square maps. All the math is integer; nothing here uses floats.

An isometric map is the square grid drawn as 2:1 diamonds. Simulate it exactly like a square map, in tile units (`find_path`, `visible_tiles`, `distance_field` and `move_box` all apply), and use an `IsoGrid` to draw it and to pick tiles. `find_path` steps diagonally too; for four-way movement, as many iso and tactics games use, call `find_path_with(&map, from, to, limits, PathMoves::Four)`. Tile `(0, 0)` is at the top, `x` runs down to the right and `y` down to the left, as in Tiled. Draw the floor on a low layer, then give walls, units and props to `push_iso_sorted`, which orders them back to front even for long walls and things standing on blocks:

```rust,fragment
use linterna::world::{IsoArt, IsoBox, IsoDraw, IsoGrid, draw_iso_tiles, iso_tile_sprite, push_iso_sorted};
let grid = IsoGrid::new(Fx::from_int(32), Fx::from_int(16));   // diamond size in draw units
draw_iso_tiles(&map, grid, min, max, &floor_sheet, |_| Some(IsoArt::flat(0)), out)?;
let wall_art = IsoArt { frame: 1, rise: Fx::from_int(16) };   // art 16 units taller than its diamond
let mut things = vec![IsoDraw {
    space: IsoBox::tile(wall, Fx::ZERO, Fx::ONE),             // footprint and height in levels
    id: wall_id, snap: true,
    item: iso_tile_sprite(grid, wall, wall_art, sprite, 1),
}];
things.push(IsoDraw {
    space: IsoBox::point(unit_feet, Fx::ZERO, Fx::ONE),        // a unit is a point at its feet
    id: unit_id, snap: false,
    item: unit_sprite_at(grid.standing_center(unit_feet, Fx::ZERO, half_height)),
});
push_iso_sorted(grid, things, out);
let under_pointer = grid.tile_at(cursor);   // cursor is a draw-space WorldPos; tile_at_level for raised floors
```

A hex map names cells by axial `Hex { q, r }` and stores them at the column and row a `HexGrid` gives (`to_offset`, `from_offset`), pointy or flat topped, odd or even offset. The square queries do not apply to hex maps; use the hex ones:

```rust,fragment
use linterna::world::{Hex, HexGrid, HexOffset, HexOrientation, draw_hex_tiles, find_hex_path, hex_move_range, hex_visible};
let grid = HexGrid::new(HexOrientation::PointyTop, HexOffset::Odd, Fx::from_int(28), Fx::from_int(32));
let at = grid.from_offset(stored);
let step_cost = |t: Tile| (!t.solid).then_some(if t.id == SWAMP { 3 } else { 1 });
let range = hex_move_range(&map, grid, at, 4, step_cost);      // cells, costs, and path_to(cell)
let path = find_hex_path(&map, grid, at, goal, limits, step_cost)?;
let seen = hex_visible(&map, grid, at, 6, &|t| t.opaque);       // sorted; symmetric line of sight
let clicked = grid.hex_at(cursor);                              // exact, for any side length
draw_hex_tiles(&map, grid, min, max, &sheet, art, out)?;        // HexArt can rise above its cell
```

`Hex` also has `neighbors`, `distance`, `ring`, `within` and `line_to`, and `HexGrid` has `center` and `corners`. `linterna::world::import::TiledMap` reads isometric and hexagonal maps: check `map.orientation`, then build the grid with `map.iso_grid()` or `map.hex_grid()` (in Tiled pixels, side length included). For staggered isometric maps use `linterna::world::StaggeredIsoGrid` with `draw_staggered_iso_tiles`. Any other Tiled orientation is refused with an error.
