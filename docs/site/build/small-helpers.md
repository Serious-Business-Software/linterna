---
title: "Small helpers"
weight: 260
description: "A list of small utilities that save a few lines in a game: config range checks, button edges, draw ids, camera options, session edits in tests and tile map helpers."
engine_version: "%%ENGINE_VERSION%%"
---

This page lists small utilities, each of which saves a few lines. The first five are in the prelude (or reached from it), the last list is in `linterna::world`.

- `ConfigError::range("speed", config.speed, 1, 40)?` checks that a config field lies in `min..=max` (any comparable, displayable type) and returns the value, or a `ConfigError` that names the field and says "must be 1 to 40". Use it in `Game::init`.
- `ButtonEdges` lives in your state; call `update(inputs)` once at the start of each tick, then ask `pressed(player, button)`, `released(player, button)` or `held(player, button)` (a button is a bit from `buttons`, and `pressed_bits(player)` gives every button that went down). It saves with serde and hashes with `hash_into`, so replays and seeks see the same presses.
- `DrawIds::new(first)` hands out draw ids in call order, `one()` for a single id and `take(count)` for the first of a block of `count`, so you need not reserve ranges by hand: make the same calls in the same order every tick and every item gets the same id every tick. `DrawList::duplicate_ids()` lists each (space, id) pair that more than one item of the same kind uses in one frame.
- `Camera` saves and loads with serde and hashes with `hash_into`, so it can live in your state. `set_keep_half_height(true)` stops bounds from shrinking the view: on an axis the bounds are too small for, the camera centres on the bounds and shows past them instead.
- `Session::with_state` edits a session's state in a test; the recorded future after the current tick is dropped, and a replay saved afterwards only verifies up to that tick (`edited_at` says where the first edit was).

In `linterna::world`:

- `TileMap::from_grid(seed, generator_id, generate, width, &tiles)` builds a map from a whole generated grid (rows of `width` tiles, top row first, first tile at `(0, 0)`, y growing down the rows). It panics if `tiles` is not a whole number of rows, and tiles outside the grid come from `generate`.
- `TileMap::reachable(start, area)` flood fills the open tiles four-way from `start` inside a `TileRect` and returns a `StepField`; `TileMap::regions(area)` splits the open tiles into four-way connected regions. Both panic when `area` holds more than `MAX_REGION_CELLS` (4,194,304) tiles.
- `move_box(&map, center, half, delta)` slides a box through the map, stopping at solid tiles, and returns a `BoxMove` with the new centre and which axes were blocked (`hit()` is true if either was).
- `PathFollower::new(path)` walks a `find_path` result: `step(pos, speed)` moves up to `speed` toward the next tile centre and returns a `PathStep` (new position, heading, whether it reached the tile), or `None` when the path is done.
- `in_view_cone(&map, eye, facing, target, ViewCone { range, min_cos, near })` says whether a viewer notices a target, within range and the cone's angle (or within `near`), with a clear line of sight.
- `draw_tiles_in_view(&map, [min, max], &ids, color_of, out)` draws only the reserved tiles that overlap a world rectangle, such as what a camera shows.
