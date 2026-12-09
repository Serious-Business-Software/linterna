# Isometric and hexagonal tile maps (I-1)

Medium feature, no separate contract. Branch `step/I-1-iso-hex` from horde-foundation `1aef218e`. First user: a planned tactics RPG.

## Goal

Games can build isometric (diamond, 2:1) and hexagonal (pointy-top and flat-top, odd and even offset, axial and cube coordinates) tile maps with the same quality as the square world: coordinate conversion both ways including picking the cell under a point, neighbours and distance, pathfinding, line of sight and field of view, a correct depth sort for iso tiles and the things standing on them, drawing helpers that emit to the existing `DrawList`, and Tiled import of both.

## Core decision: storage stays square

Both grids store their cells in the existing `TileMap`, keyed by `TileCoord`. Nothing about chunks, edits, `diff`, `from_diff`, hashing, `TileDrawIds` or the importers' tile layers changes.

- **Isometric is a projection only.** A diamond map is topologically a square grid: cell `(x, y)` of the map is cell `(x, y)` on screen, drawn as a diamond. So `find_path`, `PathFollower`, `distance_field`, `visible_tiles`, `line_of_sight`, `move_box` and the rest already work on iso maps unchanged, in sim space (one tile is one unit, as today). Iso adds the projection between sim space and draw space, picking, the depth sort and drawing.
- **Hex cells are stored by offset coordinates.** A `HexGrid` names the orientation (pointy or flat top) and the offset parity (odd or even), and converts between `Hex` (axial `q, r`, cube `s = -q - r`) and the offset `TileCoord` (`x` = column, `y` = row) a `TileMap` and Tiled use. All hex algorithms work in axial coordinates and read the map through the grid. The square-grid algorithms do not apply to hex maps (they would see square neighbours); the guide says so.

## Coordinate systems

- **Sim space:** `WorldPos` in tile units, as the square world. For iso, `TileCoord::center` and `TileCoord::from_world_pos` keep their meaning.
- **Draw space:** the `WorldPos` a `DrawList` item uses, y up as everywhere in the engine.
- **Iso projection** (`IsoGrid { half_w, half_h, level }`): sim point `(u, v)` at elevation `z` draws at `x = (u - v) * half_w`, `y = -(u + v) * half_h + z * level`. Tile `(0, 0)` is at the top and `x` runs down-right, `y` down-left, matching Tiled. `level` is the draw height of one elevation step (defaults to `2 * half_h`, one tile height).
- **Hex projection** (`HexGrid { orientation, offset, width, height, side }`): `width` and `height` are the cell's bounding box and `side` the length of the two edges parallel to the long axis (for a pointy hex the vertical edges). Pointy: centre `x = width * (q + r / 2)`, `y = -r * (height + side) / 2`. Flat: centre `x = q * (width + side) / 2`, `y = -height * (r + q / 2)`. `HexGrid::new` sets `side` to half the long axis, which is the regular shape; Tiled's `hexsidelength` can set any side.
- **Picking** is exact integer math. Iso: one `i128` division per axis. Hex: round the fractional axial position to a candidate, then test the candidate and its six neighbours with exact point-in-hexagon checks (cross products in `i128`) and take the first that contains the point, so it is exact for any `side`. A point on a shared edge goes to the first containing cell in a fixed order.

Offset conversions (with `&1` on two's complement, so negative rows work): odd-r `col = q + (r - (r & 1)) / 2`, even-r `col = q + (r + (r & 1)) / 2`, and the same with `q` and `r` swapped for flat odd-q and even-q.

## Determinism

No floats anywhere. All projection and picking use `i64`/`i128` raw Q16.16 values. Hex lines use the cube lerp with exact rationals over the step count and break ties with the usual nudge `(+1, +2, -3) * epsilon`, represented exactly as an infinitesimal coefficient, so a line from `a` to `b` is the reverse of the line from `b` to `a`. `Hex` derives serde and implements `HashState` (`q` then `r`). Searches use `BTreeMap` and `BinaryHeap` with total-order keys ending in the coordinate, as `find_path` does.

## Depth sort rule (iso)

Flat floor tiles are drawn in their own sprite layer below everything else, in back-to-front order (`x + y` ascending, then `x`). Everything with height (tall tiles, walls, units, props, multi-tile objects) is an `IsoBox`: a sim-space footprint `[x0, x1) x [y0, y1)` plus an elevation range `[z0, z1]`; a unit is a zero-size box at its feet. `iso_depth_order` sorts boxes:

- Two boxes only constrain each other when their draw-space bounds overlap.
- When they do, `A` draws before `B` if `A` is wholly behind `B` on some axis: `A.x1 <= B.x0` or `A.y1 <= B.y0` or `A.z1 <= B.z0`. For boxes that do not intersect this always picks one order.
- The order is a topological sort (Kahn) whose ready set is taken smallest first by `(x0 + y0, z0, index)`. If boxes intersect and form a cycle, the smallest remaining box is taken next, so the result is still total and deterministic.

It is `O(n^2)` in the boxes passed, meant for what one screen shows (hundreds to a few thousand). `push_iso_sorted` pushes `(IsoBox, id, DrawItem)` items to a `DrawList` in that order.

## API (crate `world`, all re-exported through `linterna::world`)

- `iso`: `IsoGrid` (`new`, `to_draw`, `from_draw`, `tile_at`, `tile_at_level`, `tile_center`, `corners`, `standing_center` for a sprite standing on a point), `IsoBox` (`tile`, `tiles`, `point`), `iso_depth_order`, `push_iso_sorted`, `IsoDraw`, `IsoArt`, `iso_tile_sprite` and `draw_iso_tiles` (floor tiles from a `TileSheet`, each with an optional extra height so a tall tile stands on its diamond).
- `hex`: `Hex` (`new`, `s`, `neighbors`, `neighbor`, `distance`, `ring`, `within`, `line_to`), `HexOrientation`, `HexOffset`, `HexGrid` (`new`, `with_side`, `to_offset`, `from_offset`, `center`, `tile_center`, `hex_at`, `tile_at`, `corners`), `hex_line_of_sight`, `hex_visible`, `find_hex_path`, `hex_move_range` (returning `HexRange`), `HexArt`, `hex_tile_sprite`, `draw_hex_tiles`.
- `import::TiledMap` gains `orientation: TiledOrientation` (`Orthogonal`, `Isometric`, `Hexagonal { orientation, offset, side_length }`) plus `iso_grid` and `hex_grid` that build the matching grid in Tiled pixels. Iso object positions are converted correctly (Tiled stores them in tile-height pixels along both map axes).

## In scope

Everything above, with tests per step, and a review capture (`crates/render/tests/iso_hex_capture.rs`) that renders an iso map with tall tiles and units and a hex map through `Capturer` and writes both PNGs.

## Out of scope

Staggered isometric maps (Tiled `staggered` orientation), hex distance fields and hex `move_box` (tactics moves cell to cell), hex object-to-cell conversion in the Tiled importer, a pointer input in the game API (picking takes a draw-space `WorldPos` the game already has), LDtk iso (LDtk has none) and new `DrawItem` shapes (iso and hex art is drawn as sprites). Accepted known gaps after review: staggered isometric maps, Tiled hex object-to-cell conversion and hex distance fields are not built; `iso_depth_order` is quadratic in the boxes passed (meant for one view) and assumes footprints do not intersect, giving intersecting boxes a fixed but possibly wrong order. Four-way square paths were added in I-13 (`find_path_with` and `PathMoves`), with eight-way kept as the default.

## Steps

| Step | What |
| --- | --- |
| I-1 | This note. |
| I-2 | `IsoGrid` projection and picking, `TileCoord::manhattan` and `chebyshev`. |
| I-3 | `IsoBox` and `iso_depth_order`. |
| I-4 | `draw_iso_tiles` and `push_iso_sorted`. |
| I-5 | `Hex` coordinates, neighbours, distance, rings, and offset conversion. |
| I-6 | Hex projection and exact picking. |
| I-7 | Hex lines, line of sight and field of view. |
| I-8 | Hex pathfinding and movement range. |
| I-9 | `draw_hex_tiles`. |
| I-10 | Tiled iso and hex import. |
| I-11 | Review capture of an iso map and a hex map to PNG. |
| I-12 | Guide section. |
| I-13 | Four-way square and iso paths, eight-way staying the default. |
