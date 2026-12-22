---
title: "Procedural levels from room templates"
weight: 340
description: "Build a level from rooms you draw by hand: Tiled room templates with doors, a JSON recipe, world::rooms generate with a seed, the movement check, variants, decoration, and linterna rooms generate, sweep and bench."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers `world::rooms`, which builds a level from rooms you draw by hand. You make room templates in Tiled, write a recipe that says which rooms a level needs, and `generate` stitches a level from a seed. The same seed, recipe and templates always give the same level, on every platform, so a seed is enough to share a level or reproduce a bug. The generator is integer-only and uses ordered collections, so it is as deterministic as the rest of your game.

You draw the rooms, so every room looks and plays as you designed it. The generator decides which rooms appear, how they connect, which variant of each is used and what is scattered over them, and it checks that the level can be played from start to exit. Everything is reachable through `linterna::world::rooms`, and `crates/world/tests/data/rooms` in the engine repository is a small working set to copy from.

## A template is a Tiled map

A template is an orthogonal Tiled map saved as `.tmj` (or `.tmj.json`). Its file name without the extension is its id. The rules:

- Map properties: `tags` (comma-separated, required, such as `crypt,combat`; each tag is lowercase letters, digits, `_` and `-`), `weight` (how often it is picked, 1 to 1000, default 1) and `seal_tile` (the tile written over a door no room uses, default 1).
- The map is 4 to 256 tiles on each side, with at most one tileset, layers that are finite and cover the whole map, and no flipped or rotated tiles.
- The tile layer named `solid` (or any tile layer with the bool property `solid`) is collision. Every other tile layer is art, copied into the level's art layer of the same name (or of the string property `into`). The template's edge must be closed everywhere except at doors, so rooms only meet through doors.
- Collision tiles whose ids are listed in the map property `one_way_tiles` (an id such as `2`, or a string such as `"2,5"`; the tileset may carry the property instead) are one-way ledges: the player jumps up through them, stands on them and can drop through. They land in the level's collision map with `solid` and `opaque` clear and their id kept, so treat a non-solid, non-empty tile there as a one-way platform in the game's collision.
- Doors are rectangle objects of class `door`, one tile thick, whole tiles, lying on an edge (up to 64 tiles wide). Give a door in a corner the string property `side`. Two rooms connect where doors on facing sides have the same width and the same optional string property `kind`. No collision tile may cover a door.
- Objects of class `spawn` and `loot` (each with an optional `table`, below) and objects of any other class (a marker) are copied into the level with their properties and their cell. A `spawn` with the string property `kind` set to `player` is the start. `waypoint` markers name the cells the player must be able to reach, and the exit room's first waypoint is the exit. Tile objects and rotated objects are not supported.
- Variants: a tile layer or object layer with the string property `variant` (a group name), and optionally `option` (default the layer's name) and `variant_weight`, is one option of that group. Each placed room keeps one option per group, chosen by weight, so one template can show crates in one room and none in another. Doors cannot be in a variant layer, and the room's edge must be closed by layers that are not variants.

A template holds at most 64 layers, 32 doors, 1,024 objects, 16 variant groups and 256 one-way ids, and a set holds at most 1,024 templates, all with the same tileset. A template that breaks a rule is refused with an error that names the template and the rule, such as that an edge cell is open outside a door.

## A recipe says which rooms

A recipe is JSON:

```json
{
  "version": 1,
  "name": "crypt",
  "require_tags": ["crypt"],
  "movement": {"mode": "platformer", "jump_height": 3, "jump_distance": 4, "dash": 0, "wall_jump": false, "height": 2},
  "main": [{"tag": "entrance"}, {"tag": "combat", "count": [3, 5]}, {"tag": "exit"}],
  "corridors": {"tag": "corridor", "chance": [1, 3], "max_run": 1},
  "branches": [
    {"tag": "shop", "count": [1, 1], "from": ["combat"], "depth": [1, 2], "filler": "corridor"},
    {"tag": "secret", "count": [0, 1], "from": ["combat", "corridor"], "depth": [1, 1], "required": false}
  ],
  "require": [{"tag": "combat", "count": [3, 5]}],
  "bounds": [512, 256],
  "max_attempts": 64,
  "tables": {"crypt_enemies": [{"value": "skeleton", "weight": 3}, {"value": "", "weight": 1}]},
  "decor": [
    {"pass": "scatter", "layer": "decor", "tiles": [40, 41], "chance": [1, 6], "on": "floor"},
    {"pass": "autotile", "layer": "terrain", "mask": "blob", "first": 16}
  ]
}
```

- `version` is 1. `name` labels the level. `require_tags` is a tag every template used must carry (here the set may hold rooms of other themes too).
- `main` is the path from the entrance to the exit. Its first and last step are one room each; steps between take a `count` range. A recipe with a single main step, such as `"main": [{"tag": "boss"}]`, makes a one-room level whose room is both the entrance and the exit, so give that template a `player` spawn for the start and a `waypoint` at its way out for the exit.
- `corridors` (optional) puts up to `max_run` (1 to 8) rooms with the given tag on each edge of the main path, with chance `chance[0]` in `chance[1]`.
- `branches` hang rooms off rooms with the listed `from` tags: `count` rooms, each a chain `depth` rooms long (a `filler` tag is needed for a depth over 1). A branch with `"required": false` may be left unreachable without failing the level.
- `require` demands a count of a tag in the level. Rooms connect as a tree (no loops), are never rotated or mirrored, and are placed door to door with no overlap, inside `bounds` (tiles, each side 1 to 4096).
- `max_attempts` (1 to 1000, default 64) is how many sub-seeds the generator tries.
- `tables` are weighted picks (1 to 256 entries, weights 1 to 1000). A `spawn` or `loot` object whose `table` property names one gets a `pick`, drawn with the level's random stream: it is the chosen value, here a kind of enemy, and an empty value means nothing.
- `decor` lists up to 64 decoration passes, run in order after the level checks out. `scatter` writes the given tile ids with the chance `[numerator, denominator]` on `floor`, `ceiling`, `wall` or `open` cells of an art layer. `autotile` writes blob or edge tiles from `first` into a layer from the collision map. Decoration writes only art layers, never collision.
- A level may have at most 256 rooms.

## Movement: the level must be playable

`movement` says how the player moves, so the generator can check that every required room can be reached and left again (`two_way`, on by default): `platformer`, `top_down` or `none`. A `platformer` takes `jump_height` (1 to 8) and `jump_distance` (1 to 16) in tiles, an optional `dash` (0 to 8) and `wall_jump`, and the player's `height` in tiles (1 to 4, default 1). The check is a box model of a jump, so give it the distance a jump really clears at its top. One-way ledges are understood. A level with a movement check covers at most 2^20 cells (`bounds` of about 1000 by 1000).

If a game moves in ways the box model cannot describe (ladders, swimming), use `none` and check with the game's own bot (see [Design by goals](design-by-goals.md)).

The start is the entrance room's `player` spawn (else its first waypoint). The exit is the exit room's first waypoint (else the cell nearest the start in that room). Every required room must have all its waypoints reachable from the start and, with `two_way`, able to get back to the exit.

## Generating a level in code

```rust,fragment
use linterna::world::rooms::{GenError, Recipe, TemplateSet, generate, generate_with};

let templates = TemplateSet::load_dir(Path::new("assets/rooms"))?;   // or TemplateSet::from_tiled_json on the web
let recipe = Recipe::from_json(&std::fs::read_to_string("assets/crypt.recipe.json")?)?;
let level = generate(&templates, &recipe, seed)?;
// level.tiles is the collision TileMap, level.layers the art TileMaps by name,
// level.rooms the placed rooms (a graph for a minimap), level.objects the spawns, loot and markers
// (with `pick` from their table), and level.start and level.exit cells.
let level = generate_with(&templates, &recipe, seed, &mut |level, rng| {
    // place what the recipe cannot say, with this level's own random stream
})?;
```

`TemplateSet::load_dir` reads every `.tmj` and `.tmj.json` file in a folder in name order; the web has no folders, so embed the files with `include_str!` and pass `(id, json)` pairs to `TemplateSet::from_tiled_json`. Tilesets must be embedded in the maps. A seed that fails an attempt tries again with the next sub-seed, up to `max_attempts`. When every attempt fails, `GenError::NoLayout` says how many failed at each stage (graph, placement, reach) and why the last one did, and `GenError::Invalid` reports a recipe that cannot work with the templates before any attempt: a table that a template names and the recipe lacks, or a template whose player spawn or waypoint does not fit the player under the movement.

`generate_with` calls your closure last, with the finished level and a random stream of its own (`HOOK_STREAM` of the level's sub-seed), to place what a recipe cannot say. It may change anything, and a game that edits collision there owns the result's playability. `level.digest()` hashes the whole level and `level.summary()` describes it as JSON (rooms, links, objects with their cells and picks, start, exit and statistics such as rooms, dead ends and path steps), which is how tests compare levels.

A generated `Level` is data. A game usually calls `generate` in `init` from its seed, keeps the `TileMap`s it needs in its state like any other tile map (see [Tile maps](tile-maps.md)), and spawns its enemies and loot from `level.objects`. Because generation is deterministic, a replay needs only the seed and the config.

## From the command line

```text
linterna rooms generate --templates assets/rooms --recipe assets/crypt.recipe.json --seed 7 --png level.png
linterna rooms sweep --templates assets/rooms --recipe assets/crypt.recipe.json --seeds 0..1000
linterna rooms bench --templates assets/rooms --recipe assets/crypt.recipe.json
```

All three take `--templates FOLDER` and `--recipe FILE`.

- `generate` makes one level for `--seed` and prints its JSON summary (or writes it to `--json FILE`). With `--png FILE` it draws a preview, `--scale N` pixels per tile (default 4). It exits with status 1 and the error when there is no level. In the preview, solid tiles are dark grey, open cells light, one-way ledges tan, doors in use green and sealed doors brown, each room has a blue-grey outline, spawns are orange, loot yellow, markers purple, the start blue and the exit red.
- `sweep` generates every seed in `--seeds a..b` (b excluded, at most 1,000,000 seeds) and reports the seeds that fail (the first 100, with their errors) and, as `[min, max, total]` over the successes, the attempts, rooms, dead ends and path steps and the room counts per tag. That is how to tune a recipe: a recipe whose failures are rare and whose spread is wide is working. `--json FILE` writes the report to a file.
- `bench` times generation per seed (`--seeds`, default `0..200`) and prints the minimum, median, 95th percentile and maximum in microseconds, with the attempts and rooms made and how many seeds failed.

## Limits and errors

- Rooms are never rotated or mirrored: draw every orientation you want as its own template.
- Levels are trees of rooms. There are no loops, so a level never offers two ways between the same rooms.
- Doors join only where width and `kind` match on facing sides. A room whose doors have no match among the templates of the next tag fails placement, and the sweep shows it as a failed seed.
- The movement check is a model. A level it accepts can still hold a jump a human finds hard, and one it rejects may be fine in your game: use `none` and your own check if the model does not fit.
- Every error names the template id or the recipe field it is about.
