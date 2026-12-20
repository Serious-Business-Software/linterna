# Linterna room generator contract (PG)

## Purpose and scope

Give any Linterna game (roguelite, metroidvania, dungeon crawler) a deterministic level generator that stitches hand-made room templates into one level. A designer draws rooms in Tiled with doors, spawn points, loot points and tags; a per-biome recipe says which rooms a level needs; the generator builds a room graph from a seed, picks templates whose doors match, places them without overlap, stitches them into chunked tile maps, checks that a player with a given movement profile can reach every required room and the exit, and retries with derived sub-seeds when a layout fails. The same seed, recipe and templates give a byte-identical level on every platform. Agents and goal runs generate and sweep thousands of seeds headlessly from the command line and get a PNG preview and a JSON summary.

Covered: the template format (Tiled maps with doors, objects, tags, variant layers), the recipe format (JSON), the public API in `world::rooms`, the algorithm (graph, placement, stitching, sealing, variants, selection tables, decoration, traversability, retries), determinism, failure behaviour, limits, the performance budget and its bench, the command line, and numbered conformance tests.

Outside this contract: graphs with loops (layouts are trees, decision 3); rooms that overlap or share tiles other than along a door's edge; rotating or mirroring templates (decision 6); ladders, swimming and vertical dashes in the movement model (decision 9; one-way ledges were added in PG-12); hex and isometric layouts (orthogonal templates only, decision 7); an editor; runtime streaming policy (the output is chunked `TileMap`s, which `world::stream` already serves); game-specific content (games live in their own repositories; the engine ships test fixtures only).

## Current path (checked 2026-12-20 on `develop` 0cd71353)

- `world::TileMap` ([tiles](../../../crates/world/src/tiles.rs)) stores 16 by 16 chunks in a `BTreeMap<ChunkCoord, Chunk>` over a generator function; `Tile { id: u16, solid, opaque }`. It hashes with `game::HashState` (`crates/world/src/state.rs`) and saves with `diff`/`from_diff`. `TileMap::from_grid` builds a map from a whole grid.
- `world::import::TiledMap` ([tiled](../../../crates/world/src/import/tiled.rs)) parses orthogonal, isometric and hexagonal `.tmj` JSON, behind the `import` feature (default on, the only user of `serde_json` in `world`). Each tile layer becomes a `TiledLayer` with a `TileMap` whose tile ids are the tileset-local index plus one, with `solid` and `opaque` always false; per-tile tileset properties are not read. Objects become `MapObject { id, name, class, layer, shape, x, y, width, height, rotation, properties }` in tile units (`TiledUnits::Tiles`) as `Fx`, and object layers keep their properties (`TiledObjectLayer`). Custom properties are a `PropertyMap` (`BTreeMap<String, PropertyValue>`). Numbers are read into `Fx` from decimal text.
- Pathfinding is top-down: `find_path`/`find_path_with` (A*, eight- or four-way, `PathLimits`), `TileMap::reachable` (four-way flood fill in a `TileRect`, capped at `MAX_REGION_CELLS` = 2^22), `distance_field`. Nothing models gravity or jumps. `game::platformer::Jump` gives a player's jump feel but no level analysis.
- Autotiling: `world::edge_mask`, `blob_mask`, `blob_index`, `AutoTileMask` and `AutotileLayer` (`crates/world/src/autotile.rs`). `world::noise_field` is sound propagation for stealth games, not procedural noise; procedural noise is `fixed::rand(seed, tick, id, stream)`, a counter-based integer hash.
- `fixed::Rng` (seed, stream, draw count; `below`, `range`, `chance`, `choose`, `shuffle`) is the seeded RNG for work outside a tick, such as building a level.
- `world` is in `FLOAT_FREE_CRATES` (`xtask/src/gate/checks/static_checks.rs`): no `f32`/`f64` anywhere in it. Its integration tests are merged into `world_tests` (`crates/world/tests/suite/main.rs`, F-68). Test data files under `tests/` must be `.json`, `.txt`, `.png`, `.wgsl` or `.csv`; the existing Tiled fixtures are named `*.tmj.json`.
- The facade re-exports the crate as `linterna::world`. The `linterna` command line (`crates/app/src/cli.rs`) has headless subcommands such as `skel-bench` and `goals`; `app` has `png` only as a dev-dependency. `png` 0.17 is already an approved, locked dependency of several crates.

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `world` | `world::rooms` (behind the existing `import` feature): templates from Tiled, recipes from JSON, graph, placement, stitching, variants, selection tables, decoration passes, traversability, `generate`, `sweep`, `Level` with its digest, summary and RGBA preview; the conformance fixtures under `crates/world/tests/data/rooms/` | none |
| `app` | `linterna rooms generate`, `linterna rooms sweep` and `linterna rooms bench` (rule 30) | `png` 0.17 moves from dev to normal dependency (`--allow-protected-edits crates/app/Cargo.toml`) |
| `linterna` | nothing new: `linterna::world::rooms` comes through the existing re-export | none |
| `docs` | GUIDE section "Procedural levels from room templates" | none |

No new crate, no new workspace member, no new approved dependency.

## Glossary

- **Template**: one hand-made room, a Tiled map of `w` by `h` tiles.
- **Door**: a 1-tile-thick strip on one side of a template, `width` tiles long, where a neighbouring room may connect.
- **Node**: one room of the level graph, with a required **role tag** (such as `combat`) and the template chosen for it.
- **Main path**: the chain of nodes from the entrance to the exit.
- **Branch**: a chain of nodes hanging off an earlier node, ending in a branch room (shop, treasure, secret).
- **Attempt**: one try at a whole level with one sub-seed. A level needs one successful attempt.
- **Standing cell**: an open cell where the player's feet can rest (rule 22).

## Template format (Tiled)

Rule 1. A template is an orthogonal Tiled map (`.tmj`, or `.tmj.json` for test data) parsed with `TiledMap` in tile units. Its id is given by the caller (`load_dir` uses the file name without `.tmj`/`.tmj.json`). Ids are unique within a set; a set orders templates by id (byte order).

Rule 2. Map properties:

| Property | Type | Default | Meaning |
| --- | --- | --- | --- |
| `tags` | string | required | Comma-separated tags, trimmed, non-empty, lowercase ASCII letters, digits, `_` and `-`. Role tags (`entrance`, `exit`, `combat`, `shop`, `treasure`, `boss`, `corridor`, `secret`) and biome tags (`crypt`) are only conventions; any tag works. |
| `weight` | int | 1 | Relative pick weight among matching templates, 1 to 1000. |
| `seal_tile` | int | 1 | The engine tile id written into the collision map over an unused door (rule 13), 1 to 65535. |
| `one_way_tiles` | string or int | the tileset's `one_way_tiles`, else none | Collision tile ids (as in the collision layers) that are one-way ledges: a comma-separated list or one int, each 1 to 65535, at most 256, never the `seal_tile` (added in PG-12). When the map lacks it, the same property on the template's tileset applies. |

Rule 3. Tile layers. A tile layer is a **collision layer** when its name is `solid` or it has the bool property `solid` set true; every other tile layer is an **art layer**. Collision layers merge into the level's collision map with `solid` and `opaque` set on every non-empty tile, except tiles whose id is in `one_way_tiles`, which are **one-way ledges** (rules 13 and 22); art layers go into the level's art layer of the same name, or of the name in the string property `into`. Layers are finite and exactly `w` by `h` at offset 0, 0, and may not flip or rotate tiles (Tiled's transform bits; the level has nowhere to keep them). A template uses at most one tileset; all templates in a set that have a tileset name the same one (tile ids are tileset-local, so mixing tilesets would mix ids).

Rule 4. Variant layers. A tile or object layer with the string property `variant` belongs to that variant group; its string property `option` names its option (default: the layer's name) and its int property `variant_weight` (1 to 1000, default 1) weighs the option, read from the option's first tile layer in tile-layer order, else its first object layer in object-layer order (`TiledMap` keeps the two kinds in separate lists). Object layer names must be unique, since objects name their layer only by name. For each placed room and each group (in group-name order) the generator picks one option; only the chosen option's layers (tile and object) are stitched. Layers without `variant` are always stitched.

Rule 5. Doors are rectangle objects of class `door`, with integer `x`, `y`, `width` and `height`, lying inside the template on one edge and one tile thick across it. The side is the edge the rectangle touches (a horizontal strip on row 0 is `top`, on row `h-1` is `bottom`; a vertical strip on column 0 is `left`, on column `w-1` is `right`); a door that qualifies for two sides (a 1 by 1 door in a corner) needs the string property `side` (`left`, `right`, `top`, `bottom`) and is refused without it. `offset` is the door's first tile along its edge (its `y` for left and right, its `x` for top and bottom) and `width` its length, 1 to 64. The optional string property `kind` (default empty) must match for two doors to connect. Doors of one template may not overlap. 

Rule 5a. Closed edges. Every edge cell of a template that is not a door cell must be solid (a non-empty tile that is not a one-way ledge) in the collision layers that are not variants, and every door cell must be empty in every collision layer, variants included. So two rooms can only touch through doors, and a variant can never close a used door.

Rule 6. Other objects, by class: `spawn` (a point or rectangle; string property `table` optional), `loot` (string property `table` optional) and anything else, which is a **marker** passed through with its class (`waypoint` markers are also used by rule 24). Every object keeps its name, class, shape bounds (`x`, `y`, `width`, `height` in tiles as `Fx`) and properties. Rotation must be 0. Objects must lie within the template. Tile objects (Tiled objects with a `gid`) are not supported: the importer does not mark them and Tiled places them by their bottom edge, so they would land one tile height off; the GUIDE says so.

Rule 7. Limits: templates are 4 to 256 tiles on each side; at most 32 doors, 1,024 objects, 64 layers and 16 variant groups per template; at most 1,024 templates per set. A template breaking any rule is refused with `RoomError::Template { id, message }` naming the object or layer.

## Recipe format (JSON)

Rule 8. A recipe is one JSON object; unknown fields are refused (`deny_unknown_fields`, naming the field), as are numbers that are not integers (serde's message, which gives the line and column rather than the field).

```json
{
  "version": 1,
  "name": "crypt",
  "require_tags": ["crypt"],
  "movement": {"mode": "platformer", "jump_height": 3, "jump_distance": 4, "dash": 0, "wall_jump": false, "height": 2},
  "main": [
    {"tag": "entrance"},
    {"tag": "combat", "count": [3, 5]},
    {"tag": "exit"}
  ],
  "corridors": {"tag": "corridor", "chance": [1, 3], "max_run": 1},
  "branches": [
    {"tag": "shop", "count": [1, 1], "from": ["combat"], "depth": [1, 2], "filler": "corridor"},
    {"tag": "treasure", "count": [1, 1], "from": ["combat"], "depth": [1, 1]},
    {"tag": "secret", "count": [0, 1], "from": ["combat", "treasure"], "depth": [1, 1], "required": false}
  ],
  "require": [{"tag": "combat", "count": [6, 10]}],
  "bounds": [512, 256],
  "max_attempts": 64,
  "tables": {
    "crypt_enemies": [{"value": "skeleton", "weight": 3}, {"value": "bat", "weight": 1}, {"value": "", "weight": 1}]
  },
  "decor": [
    {"pass": "scatter", "layer": "decor", "tiles": [40, 41, 42], "chance": [1, 6], "on": "floor"},
    {"pass": "autotile", "layer": "terrain", "mask": "blob", "first": 16}
  ]
}
```

| Field | Default | Meaning |
| --- | --- | --- |
| `version` | required | Must be 1. |
| `name` | required | For reports. |
| `require_tags` | `[]` | Only templates carrying all of these tags are used (biome filtering). |
| `movement` | required | Rule 21: `{"mode": "none"}`, `{"mode": "top_down"}` or `{"mode": "platformer", ...}`. |
| `main` | required | Main path steps in order; each `count` (default `[1, 1]`) is an inclusive range, `min >= 1` except middle steps, which may be 0. The first step's count must be exactly 1 (the entrance, the root); so must the last (the exit). At least one step; a single step makes a one-room level whose room is both the entrance and the exit (rule 24, added in PG-11). |
| `corridors` | none | On each main-path edge, with chance `chance[0]` in `chance[1]` (`0 <= chance[0] <= chance[1]`, `chance[1] >= 1`), insert 1 to `max_run` (default 1, at most 8) nodes of `tag`. |
| `branches` | `[]` | Each: `count` branches of `depth` nodes (inclusive ranges, `depth >= 1`); the last node has `tag`, the others `filler` (required when `depth` can exceed 1). Each branch attaches to a node, created earlier, whose tag is in `from`. `required` (default true) says whether rule 24 must reach the branch's rooms. |
| `two_way` | true | Rule 24a: every required room must have a way back toward the exit. |
| `require` | `[]` | Tag counts the finished graph must meet (inclusive); a miss fails the attempt as a graph failure. |
| `bounds` | `[1024, 1024]` | The level's largest width and height in tiles. |
| `max_attempts` | 64 | 1 to 1,000. |
| `tables` | `{}` | Named weighted pick lists (rule 16). Values are strings; weights 1 to 1000. |
| `decor` | `[]` | Decoration passes in order (rule 18). |

Rule 9. Validation before any attempt: every tag a recipe can create has at least one usable template (after `require_tags`); every `table` named by a template object exists in the recipe's tables when that template is usable; a recipe whose largest possible node count (every count, depth and corridor run at its maximum, a corridor run on every main edge) exceeds 256, or whose ranges are inverted, is refused; with a movement other than `none`, `bounds[0] * bounds[1]` may not exceed `MAX_REACH_CELLS` (2^20); a usable template whose `player` spawn or `waypoint` cell (rule 24) does not fit the player (rule 22, height 1 for top-down) or whose landing, computed on the template alone with cells outside it open (so a fall through a bottom door leaves it), leaves the template is refused (this check arrives with PG-6b). These give `GenError::Invalid(RoomError::Recipe { field, message })`, never a retry.

## API seam

Everything lives in `world::rooms`, compiled with the `import` feature. Signatures omit derives, visibility and bodies unless they matter. Every collection is a `Vec` in a defined order or a `BTreeMap`/`BTreeSet`.

```rust
pub enum Side { Left, Right, Top, Bottom }
pub struct Door { pub side: Side, pub offset: u32, pub width: u32, pub kind: String }
pub enum ObjectKind { Spawn, Loot, Marker }
pub struct TemplateObject {
    pub kind: ObjectKind, pub class: String, pub name: String,
    pub x: Fx, pub y: Fx, pub width: Fx, pub height: Fx,          // tiles, template-relative
    pub table: Option<String>, pub variant: Option<(String, String)>, // (group, option)
    pub properties: PropertyMap,
}
pub struct TemplateLayer {
    pub name: String,          // target layer (after `into`); ignored for collision layers
    pub collision: bool,
    pub variant: Option<(String, String)>,
    pub tiles: Vec<u16>,       // w * h, row-major, 0 = empty
}
pub struct RoomTemplate {
    pub id: String, pub size: [u32; 2], pub tags: BTreeSet<String>, pub weight: u32,
    pub seal_tile: u16, pub tileset: Option<String>,
    pub layers: Vec<TemplateLayer>,
    pub one_way: BTreeSet<u16>,    // collision tile ids that are one-way ledges (rule 2, PG-12)
    pub doors: Vec<Door>, pub objects: Vec<TemplateObject>,
    pub variant_weights: BTreeMap<(String, String), u32>,
}
impl RoomTemplate {
    pub fn from_tiled(id: &str, map: &TiledMap) -> Result<Self, RoomError>;
    pub fn validate(&self) -> Result<(), RoomError>;   // rules 2 to 7, for hand-built templates
}
pub struct TemplateSet { /* sorted by id */ }
impl TemplateSet {
    pub fn new(templates: Vec<RoomTemplate>) -> Result<Self, RoomError>;   // validates, sorts, checks ids and tilesets
    pub fn from_tiled_json(files: &[(&str, &str)]) -> Result<Self, RoomError>; // (id, json): for include_str! on the web
    pub fn load_dir(dir: &Path) -> Result<Self, RoomError>;  // *.tmj and *.tmj.json, not on wasm
    pub fn templates(&self) -> &[RoomTemplate];
}

pub struct Recipe { /* the parsed fields above */ }
impl Recipe { pub fn from_json(json: &str) -> Result<Self, RoomError>; }

pub enum Movement { None, TopDown, Platformer(Platformer) }
pub struct Platformer { pub jump_height: u32, pub jump_distance: u32, pub dash: u32, pub wall_jump: bool, pub height: u32 }

pub struct PlacedRoom {
    pub node: u32, pub template: String, pub tag: String, pub rect: TileRect,
    pub parent: Option<u32>, pub depth: u32, pub required: bool, pub main_path: bool,
    pub variants: BTreeMap<String, String>,   // group -> chosen option
}
pub struct RoomLink { pub parent: u32, pub child: u32, pub side: Side, pub cells: TileRect } // the parent's door cells
pub struct PlacedObject {
    pub room: u32, pub kind: ObjectKind, pub class: String, pub name: String,
    pub x: Fx, pub y: Fx, pub width: Fx, pub height: Fx,          // level tiles
    pub pick: Option<String>,   // the table's choice, when it has a table
    pub properties: PropertyMap,
}
pub struct LevelStats {
    pub rooms: u32, pub rooms_by_tag: BTreeMap<String, u32>,
    pub main_rooms: u32, pub dead_ends: u32, pub max_depth: u32,   // dead ends: rooms other than the entrance and the exit with one link
    pub path_steps: Option<u32>,   // moves from start to the exit in rule 22's graph; None for Movement::None
    pub reachable_cells: u32, pub attempts: u32,
}
pub struct Level {
    pub seed: u32, pub attempt: u32, pub sub_seed: u32, pub recipe: String,
    pub bounds: TileRect,
    pub tiles: TileMap,                       // collision map: solid and opaque on every non-empty tile but one-way ledges
    pub layers: BTreeMap<String, TileMap>,    // art layers
    pub rooms: Vec<PlacedRoom>,               // node order
    pub links: Vec<RoomLink>,                 // child order
    pub objects: Vec<PlacedObject>,           // room order, then template object order
    pub start: Option<TileCoord>, pub exit: Option<TileCoord>,
    pub stats: LevelStats,
}
impl Level {
    pub fn digest(&self) -> StateHash;               // rule 27
    pub fn summary(&self) -> serde_json::Value;      // rule 29
    pub fn preview_rgba(&self, templates: &TemplateSet, scale: u32) -> ([u32; 2], Vec<u8>); // rule 30; the doors come from the templates
}

pub enum RoomError { Template { id: String, message: String }, Recipe { field: String, message: String } }
pub enum Failure { Graph(String), Placement(String), Reach(String) }
pub enum GenError {
    Invalid(RoomError),
    NoLayout { seed: u32, attempts: u32, graph: u32, placement: u32, reach: u32, last: Failure },
}

pub fn generate(templates: &TemplateSet, recipe: &Recipe, seed: u32) -> Result<Level, GenError>;
pub fn generate_with(templates: &TemplateSet, recipe: &Recipe, seed: u32,
                     decorate: &mut dyn FnMut(&mut Level, &mut Rng)) -> Result<Level, GenError>;

pub struct SweepReport {
    pub seeds: u32, pub ok: u32, pub failed: Vec<(u32, String)>,   // (seed, error), seed order, at most 100 kept
    pub attempts: [u32; 3],            // min, max, total over successes
    pub rooms: [u32; 3], pub dead_ends: [u32; 3], pub path_steps: [u32; 3],
    pub tags: BTreeMap<String, [u32; 3]>,
}
pub fn sweep(templates: &TemplateSet, recipe: &Recipe, seeds: Range<u32>) -> SweepReport;
```

`RoomError`, `Failure` and `GenError` implement `Display` and `std::error::Error`; every message names the template, object, layer or recipe field.

## Algorithm

Rule 10a. Draw primitives. An inclusive range `[a, b]` is always drawn, even when `a == b`, as `rng.range(a, b + 1)` (one draw). A weighted pick over a list in a stated order is `pick_weighted(rng, weights)`: one `rng.below(sum)` draw `r`, then the first item whose running total of weights exceeds `r`. A uniform choice among `n` items is one `rng.below(n)` draw. A shuffle is `Rng::shuffle` on the list in its stated order.

Rule 10. Sub-seeds and streams. Attempt `k` (0-based) uses `sub_seed = fixed::rand(seed, k, 0, ROOMS_SALT)` with `ROOMS_SALT = 0x524F_4F4D`. Within an attempt each job draws from its own `Rng::with_stream(sub_seed, stream)`: graph 1, placement 2; per-room jobs are keyed by node so one room's draws never shift another's: variants `Rng::with_stream(sub_seed, 0x100 + node)`, tables `Rng::with_stream(sub_seed, 0x1_0000 + node)`, decoration `Rng::with_stream(sub_seed, 0x2_0000 + pass index)` and the `generate_with` hook `Rng::with_stream(sub_seed, 0x3_0000)`.

Rule 11. Graph. Nodes are numbered in creation order. (a) Main path: for each step, draw its count (rule 10a) and append that many nodes of its tag, each linked to the previous main node. (b) Corridors: for each main-path edge in order, one `chance` draw; on success, one draw of `[1, max_run]`, and insert that many corridor nodes between the two (the edge's child is re-parented to the last corridor node; node numbers stay creation order). (c) Branches, in recipe order: draw `count`; for each branch draw `depth`, then choose its parent uniformly (rule 10a) among existing nodes with a tag in `from` that still have spare door capacity (the largest door count among their usable templates minus their current degree is at least 1), in node order; no candidate fails the attempt (graph failure). Append the filler nodes then the tagged node as a chain. (d) Check `require`; a miss is a graph failure. `required` is true for main-path and corridor nodes and from the branch for branch nodes; `depth` is the graph distance from the root.

Rule 12. Placement, in breadth-first order from the root (children in node order). A template is **usable** for a node when it carries the node's tag and every `require_tags` tag and has at least as many doors as the node's degree. The root takes `pick_weighted` among its usable templates in id order, placed with its top-left at (0, 0). For each child, every draw is made before any candidate is tried, in this order: (1) shuffle the parent's free doors, listed in door order; (2) order the child's usable templates by repeated `pick_weighted` without replacement, one draw per pick including the last; (3) for each template in that order, shuffle all its doors, listed in door order. The candidates are then, for each parent door in its shuffled order, each template in its order, each of that template's doors in its shuffled order, those whose side is opposite the parent door's with equal `width` and `kind`. The child's position follows from the two doors (right to left: `child.x = parent.x + parent.w`, `child.y = parent.y + p.offset - c.offset`; bottom to top: `child.y = parent.y + parent.h`, `child.x = parent.x + p.offset - c.offset`; and mirrored). The first candidate whose rectangle overlaps no placed room (half-open rectangles, so shared edges are fine) and keeps the bounding box of all rooms (coordinates may go negative) at most `bounds[0]` wide and `bounds[1]` high wins; its two doors become used. No winner fails the attempt (placement failure). There is no backtracking inside an attempt; the next attempt is the retry.

Rule 13. Stitching, in node order. Each room's chosen collision layers write every non-empty tile at the room's offset into `Level::tiles` with `solid` and `opaque` set, later layers over earlier ones; art layers write into `Level::layers[name]` the same way with the flags clear. A one-way ledge tile is written with `solid` and `opaque` clear and its id kept, and never over a solid tile, while a solid tile replaces a ledge; so a non-solid, non-empty tile of `Level::tiles` is a ledge, which a game's collision treats as one-way. Every door of the room not used by a link is sealed: its cells get `Tile { id: seal_tile, solid: true, opaque: true }` in `Level::tiles`. All maps are `TileMap::new(seed, 0, empty)` with edits only, so they are chunked, save with `diff` and stream with `world::stream`.

Rule 14. Variants: for each room, for each group in name order, one `pick_weighted` among the group's options in option-name order (rule 10's per-room stream). Unchosen layers and objects are skipped.

Rule 15. Objects: every chosen object is translated by the room's offset, in room order then template order.

Rule 16. Selection tables: an object with a `table` gets `pick` from one `pick_weighted` over the table's entries in recipe order, on its room's table stream, in object order. An empty string value is a valid pick (for example "no enemy here").

Rule 17. Bounds: `Level::bounds` is the smallest rectangle holding every room.

Rule 18. Decoration passes run after rule 24 succeeds (they never change collision, so they cannot break traversability) and before the `generate_with` hook, in order:
- `scatter`: for every cell of every room (cells in no room are skipped and, for `on` and for `autotile`, count as solid like cells outside `bounds`), place one of `tiles` into art layer `layer` where the cell is open in `Level::tiles` and not a one-way ledge, empty in that layer, matches `on` (`floor`: the cell below is solid or a one-way ledge; `ceiling`: the cell above is solid; `wall`: the cell left or right is solid; `open`: any open cell) and `fixed::rand(sub_seed, x as u32, y as u32, 0x2_0000 + pass index)` (two's complement casts) passes the `chance` (`rand_below(r, chance[1]) < chance[0]`), choosing the tile by `rand_below(mix32(r), tiles.len())`. It uses no `Rng` draws, so a pass is a pure function of the cell.
- `autotile`: for every solid cell of `Level::tiles`, write `first + index` into art layer `layer`, where `index` is `blob_index(blob_mask(..))` for `"mask": "blob"` or `edge_mask(..)` for `"mask": "edge"` over solid neighbours (cells outside `bounds` count as solid), using the existing `world` helpers.
- The `generate_with` hook may change anything; a game that edits collision there owns its traversability.

## Traversability

Rule 19. The check runs on the stitched `Level::tiles` within `bounds`; cells outside `bounds`, and cells inside `bounds` that lie in no room, count as solid.

Rule 20. `Movement::None` skips the check (`path_steps` is `None`). `Movement::TopDown` is a four-way breadth-first search over open cells (one-way ledges are open), with the same room mask, step counts and move storage as the platformer search (neighbours in the order up, left, right, down); it equals `TileMap::reachable` on a map where cells in no room are solid, without copying the map.

Rule 21. `Platformer` fields: `jump_height` (tiles the feet can rise, 1 to 8), `jump_distance` (the widest gap, in tiles, a jump clears at any height, 1 to 16), `dash` (extra gap tiles a dash in the air adds, 0 to 8), `wall_jump`, `height` (the player's height in tiles, 1 to 4; the player is one tile wide). These describe the game's real movement; the game picks them from its `JumpConfig` and tests.

Rule 22. A cell `(x, y)` **fits** when `(x, y - height + 1)` to `(x, y)` are all open; one-way ledges count as open, so the player passes through them from below and from the side. A **standing cell** fits and has a solid cell or a one-way ledge below. A **wall cell** (only with `wall_jump`) fits, is not standing and has a solid cell (not a ledge) left or right of its feet cell `(x, y)`. Nodes are standing and wall cells.

Rule 23. Moves. Let `reach = jump_distance + dash + 1`. The **landing** of a fitting cell is the first standing cell at or below it in its column reached through fitting cells, or none when the fall leaves `bounds` or hits a cell that does not fit; the **catch** of a fitting cell is the same but also stops at the first wall cell (with `wall_jump`; without it, catch equals landing). Both are computed once per attempt, bottom-up per column, in O(cells). From a node `(x, y)`, for each rise `u` in `0..=jump_height` (outer loop) and each travel `d` in the order `0, 1, -1, 2, -2, ..., reach, -reach` (inner loop): the path rises from `(x, y)` to `(x, y - u)` (every cell fits), travels along row `y - u` to `(x + d, y - u)` (every cell fits), and the move's target is the catch of `(x + d, y - u)` (a target equal to the node itself is ignored). From a standing cell above a one-way ledge, the first move is dropping through it, whose target is the landing of `(x, y + 1)` (PG-12); a fall or a catch that passes a ledge stops on it, since the cell above a ledge is standing, but one whose feet start inside the ledge falls through. From a wall cell, the moves allowed are letting go, whose target is the landing of `(x, y + 1)`, and moves whose `d` is at least 1 and points away from a solid side of its feet cell; a wall cell with solid on both sides can only let go. Rises and travels are checked incrementally, so a blocked cell ends every longer move in that direction. A gap of `g` empty columns between two ledges is crossed when `g <= jump_distance + dash`. Wall jumps therefore need a wall to push off and another to land on: a single wall cannot be climbed, a shaft two or more tiles wide between two walls can. This is a box model of a jump arc: conservative around obstacles (it needs a clear column and a clear row), and it treats `jump_distance` as reachable at any rise, so the game must give the distance a jump reaches at its top. Breadth-first search over moves gives each reached node its step count; neighbours are visited in the loop order above, so the result is deterministic. Work per attempt is at most `MAX_REACH_CELLS * (jump_height + 1) * (2 * reach + 1)` move checks of O(1) each, and is in practice proportional to the level's open area. The forward moves of reached nodes are kept (as start offsets plus targets) for rule 24a; more than `MAX_REACH_MOVES` (2^24) of them fails the attempt as a reach failure with that reason.

Rule 24. Start, targets and success. An object's **cell** is `(floor(x + width / 2), ceil(y + height) - 1)`, level-relative: the cell above its bottom edge, so a point placed on the floor's top edge names the cell standing on it. Its **node** is the landing of its cell (platformer) or its cell (top-down, where the player is 1 tile high). The start is the node of the entrance room's first `spawn` with the string property `kind` set to `player`, else of its first `waypoint` marker, else the entrance room's first node in row order (top row first); no start is a reach failure. A room is reached when any reached node lies inside its rectangle, or, if the room has `waypoint` markers, when every waypoint's node is reached. The entrance room is node 0; the exit room is the last main node (the main-path node with no main-path child). The exit nodes are the exit room's first `waypoint` node, else every node inside its rectangle; `Level::exit` is the exit node with the fewest steps (row order on ties), and an exit room with no reached exit node fails first, naming the exit room. In a one-room level (rule 8) the entrance is the exit room: the start comes from its `player` spawn and the exit from its first waypoint, so a template made for one-room recipes has both and the check proves the way between them (with no waypoint every node is an exit and `path_steps` is 0; with no `player` spawn the first waypoint is both start and exit). Every `required` room and the exit must be reached; otherwise the attempt fails as a reach failure naming the first unreached room by node and template. `path_steps` is the smallest step count among the exit nodes; `reachable_cells` the number of reached nodes. Under `Movement::None` the start and exit are still computed as for top-down, and nothing is checked.

Rule 24a. Two-way. With `two_way` (the default), a breadth-first search over the reversed kept moves, starting from every exit node (rule 24), marks the nodes that can reach the exit, and every required room must hold a node that is both reached and can reach the exit; otherwise it is a reach failure naming the room (a one-way drop into a dead end).

Rule 25. Retries. Attempts run in order `0, 1, ...` up to `max_attempts`; the first success is the level. When all fail, `GenError::NoLayout` gives the seed, the attempt count, the number of graph, placement and reach failures, and the last failure. Validation errors (rule 9) never retry.

## Determinism

Rule 26. Only integers and `Fx`; no floats (the gate's float-free scan covers `world`); no `HashMap`/`HashSet`; every iteration is over a `Vec` in a defined order or a `BTreeMap`/`BTreeSet`; randomness only from rule 10's streams; nothing reads the clock, the environment, threads or the file system during generation (`load_dir` reads files in sorted name order before it). So the same seed, recipe and template set give the same `Level` on every platform.

Rule 27. `Level::digest` folds, with `game::StateHasher`, in this order: seed, attempt, sub-seed; bounds; `tiles` (its `HashState`); each art layer as name bytes then map; each room (node, template bytes, tag bytes, rect, parent or `u32::MAX`, variants); each link; each object (room, kind, class, name, position and size, pick, properties in key order); start and exit. Encodings: a string folds as its byte length then its bytes in 4-byte little-endian words, the last zero-padded; a `TileRect` as min x, min y, width, height; an `Option` as 0 for none, else 1 then the value; `ObjectKind` as 0 spawn, 1 loot, 2 marker; a `PropertyValue` as its tag (0 bool, 1 int, 2 float, 3 string, 4 colour, 5 file, 6 object, 7 class) then the value (bool as 0 or 1, int as low then high 32 bits, float as its raw `Fx`, strings as above, object id as `u32`); a map as its length then its entries in key order. Two levels are equal for this contract when their digests and summaries are equal.

Rule 28. The fixture set's golden digests for seeds 1, 2 and 3 are pinned as literals in a test, so the test fails on any platform (the Mac locally, Linux at the gate) that generates anything else.

## Agent surface

Rule 29. `Level::summary` returns JSON: `recipe`, `seed`, `attempt`, `sub_seed`, `digest` (16 hex digits), `bounds`, `start`, `exit`, `stats`, `rooms` (node, template, tag, rect, parent, depth, required, main path, variants), `links`, and `objects` (room, kind, class, name, `cell` (rule 24's object cell, so the JSON holds no fractions), pick). Rectangles are `[x, y, width, height]`, cells `[x, y]`. Object properties are left out to keep it small. Keys are in alphabetical order (`serde_json` without `preserve_order`, which `world` does not turn on).

Rule 30. `linterna rooms` (in `app`), headless only:
- `linterna rooms generate --templates <dir> --recipe <file> --seed <n> [--png <file>] [--scale <n>] [--json <file>]` prints the summary (or writes it) and optionally a PNG preview: one `scale` by `scale` block per tile (default 4): solid tiles dark grey, open cells inside a room light, one-way ledges tan, outside rooms black, unused-door seals brown, doors in use green, the start blue, the exit red, spawns orange, loot yellow, markers purple, and a 1-pixel room outline; colours are fixed constants. A failure prints the error and exits 1.
- `linterna rooms sweep --templates <dir> --recipe <file> --seeds <a>..<b> [--json <file>]` prints the `SweepReport` as JSON and exits 0 even when some seeds fail (the report says which); at most 1,000,000 seeds per call.
- `linterna rooms bench --templates <dir> --recipe <file> [--seeds <a>..<b>]` (default `0..200`) generates each seed and prints the wall time per seed (min, median, 95th percentile, max, in microseconds), the attempts and the room counts. The figures are targets the owner reads, not gate checks.

## Limits and performance budget

Rule 31. Work is bounded: at most 256 nodes, 1,000 attempts, `bounds` at most 4,096 by 4,096 tiles and, when a movement check runs, at most `MAX_REACH_CELLS` (2^20) cells (checked at validation, rule 9), a branch `from` list of at most 32 tags, 256 tables of at most 256 entries, 64 decoration passes, and 256 tiles per scatter pass.

Rule 32. Budget: on the conformance fixture recipe (about 10 to 14 rooms of up to 40 by 24 tiles with the platformer check), `linterna rooms bench` in a release build on the Mac should show a median under 5 ms and a 95th percentile under 20 ms per seed, retries included, and `linterna rooms sweep` over 1,000 seeds should finish in under 20 seconds. Generation is meant to run at level start in a browser: wasm is roughly two to three times slower than native, which keeps the median within a 60 Hz frame. Steps that exceed this record the figures and the cost in the LOG; no wall-clock assertion goes into a test.

## Integration

- The facade re-export makes it `linterna::world::rooms`; a web game embeds its templates and recipe with `include_str!` and calls `TemplateSet::from_tiled_json` (embedded tilesets only: `TiledMap::from_json` cannot open an external `.tsj`) and `Recipe::from_json` in `Game::init` with the session seed, so a level is a pure function of the seed and replays, saves and netplay work unchanged (the level need not be saved; rebuilding it from the seed is exact).
- A game draws `Level::tiles` and `Level::layers` with `draw_tile_sprites`, collides with `move_box` on `Level::tiles`, spawns from `Level::objects`, and draws a minimap from `Level::rooms` and `Level::links`.

## Decisions

1. **Inside `world`, behind `import`.** The generator reads Tiled templates and JSON recipes, which need `serde_json`, already the `import` feature's dependency; templates' custom properties are `import::PropertyMap`. A separate crate would add a workspace member and duplicate the tile types for no gain. `import` is on by default and builds for wasm.
2. **Rooms abut at doors; there is no corridor carving.** Two rooms connect when facing doors of equal width and kind line up across their shared edge. Corridors are ordinary templates tagged `corridor`. Hand-made rooms stay exactly as drawn, which is what designers expect from template stitching.
3. **Trees, not graphs with loops.** Abutting placement with loops needs a constraint solver and often fails; trees with branches cover the common roguelite layouts (critical path plus side rooms). A loop can be faked in a template (a room with an internal loop). Loops are a possible later extension.
4. **No backtracking within an attempt.** Exhaustive candidates per node plus whole-level retries keep the algorithm simple, bounded and easy to reproduce; the sweep shows the retry rate for a recipe, and a recipe with a high rate needs more door variety, not a smarter solver.
5. **Per-room streams.** Variants and tables use a stream keyed by node, so editing one room's options does not reshuffle every other room's picks, and a level diff after a template edit stays local.
6. **No rotation or mirroring.** Platformer rooms are not symmetric under rotation (gravity), and mirroring changes art. A designer draws the mirrored room as its own template.
7. **Orthogonal only.** Isometric layouts are the square grid drawn differently and work as is (the template is orthogonal in Tiled); hex is refused.
8. **Box model for jumps.** An exact arc simulation would tie the check to one game's physics. The box model (rule 23) is conservative around obstacles, fast and integer, and the parameters come from the game's own jump. Games needing more use `Movement::None` and check with their own bot in `generate_with` or with design by goals.
9. **Movement model limits.** No ladders, water or vertical dashes; templates that rely on them should mark their rooms with `waypoint`s only where the box model applies, or the recipe uses `Movement::None`. Changed in PG-12 (2026-12-20): v1 also left out one-way platforms, which made Saltmarrow's timber ledges count as solid (stricter than the game). One-way ledges are now in the model: tiles named by `one_way_tiles` (a map or tileset property, since the importer reads no per-tile properties) are open to fit, standable from above and droppable through (rules 2, 13, 22, 23). They are stored in `Level::tiles` as non-solid tiles rather than in a new field, so a level with no ledges is unchanged and keeps its golden digest.
10. **CLI in `app`.** The command line already hosts headless tools; the PNG is written with `render::readback::RgbaImage`, which `app` already has, so `png` stays a dev-dependency (as built in PG-9b).

## Steps

Each step is one commit with its tests and a LOG entry, at most 300 changed lines of non-test Rust.

| Step | What | First failing test |
| --- | --- | --- |
| PG-0 | This contract | none (docs only, `--no-test-reason`) |
| PG-1 | Template model and `RoomTemplate::from_tiled` (rules 1 to 3, 5, 6) | `rooms_templates.rs` |
| PG-1b | Variants (rule 4), `validate` (rules 5a, 7) and `TemplateSet` | `rooms_template_set.rs` |
| PG-2 | `Recipe::from_json` and its own checks (rule 8, rule 9 except the template parts) | `rooms_recipe.rs` |
| PG-3 | Graph (rules 10 and 11) and `Recipe::check_templates` (rule 9's template parts) | `rooms_graph.rs` |
| PG-4 | Placement (rule 12) | `rooms_place.rs` |
| PG-5 | Stitching, seals, variants, objects, tables (rules 13 to 17) | `rooms_stitch.rs` |
| PG-6 | Moves and search (rules 19 to 23) | `rooms_reach.rs` |
| PG-6b | Start, targets, two-way and the template fit checks (rules 9 fit part, 24, 24a) | `rooms_reach_rooms.rs` |
| PG-7 | `generate`, retries and stats (rule 25) on the fixture set | `rooms_generate.rs` |
| PG-7b | Digest, summary, sweep and golden digests (rules 27 to 29) | `rooms_digest.rs` |
| PG-8 | Decoration passes and the hook (rule 18) | `rooms_decor.rs` |
| PG-9 | `Level::preview_rgba` (rule 30, the picture) | `rooms_preview.rs` |
| PG-9b | `linterna rooms generate`, `sweep`, `bench` (rule 30) | `crates/app/tests/rooms_cli.rs` |
| PG-10 | GUIDE section and LOG figures from the bench | none (docs only) |
| PG-11 | One-room recipes (rules 8 and 24) | `rooms_one_room.rs` |
| PG-12 | One-way ledges (rules 2, 3, 5a, 13, 18, 20, 22, 23, 30; decision 9) | `rooms_one_way.rs` |

## Conformance tests

Test files are new files under `crates/world/tests/` (and `crates/app/tests/` for the CLI), each added to its crate's `tests/suite/main.rs`. Fixture templates and recipes live in `crates/world/tests/data/rooms/` as `*.tmj.json` and `*.recipe.json`.

1. PG-T1 (`rooms_templates`): a fixture template loads with its size, tags, weight, seal tile, collision and art layers, doors (side, offset, width, kind), spawns, loot, markers and variant groups.
2. PG-T2: door sides are inferred from edges; a corner door without `side` is refused; a door not on an edge, not one tile thick, overlapping another, or wider than 64 is refused, each naming the object.
3. PG-T3: an edge cell left open outside a door, a door cell made solid by a variant layer, a flipped tile, duplicate object layer names, missing `tags`, a bad tag, an out-of-range weight or seal tile, a non-orthogonal map, an infinite layer, a layer of the wrong size, two tilesets, a rotated object and an object outside the room are each refused naming the template.
4. PG-T4: `TemplateSet::new` sorts by id, refuses duplicate ids and mixed tilesets; `load_dir` reads `*.tmj` and `*.tmj.json` in name order and ignores other files.
5. PG-T5 (`rooms_recipe`): the fixture recipe parses with every field; defaults apply; an unknown field, a float, version 2, inverted ranges, an empty main path, a first or last main step whose count is not 1, a branch needing a missing filler, and too many nodes are refused naming the field.
6. PG-T6: validation against a template set refuses a tag with no usable template (after `require_tags`) and a template object naming a missing table, before any attempt.
7. PG-T7 (`rooms_graph`): the graph for a fixed sub-seed has the main path in order, corridors only on main edges, branches attached to `from` tags with spare capacity, filler then tagged nodes, depths and `required` flags as specified; the same sub-seed gives the same graph; a `require` miss and a branch with no candidate are graph failures.
8. PG-T8 (`rooms_place`): placed rooms never overlap, every link's two doors face each other with equal width and kind and their cells are adjacent across the shared edge, bounds are respected, and a recipe that cannot fit (bounds too small) is a placement failure.
9. PG-T9 (`rooms_stitch`): stitched tiles equal the templates' tiles at their offsets; collision tiles are solid and opaque, art tiles are not; unused doors are sealed with the seal tile and used doors stay open; maps hold only edits.
10. PG-T10: variants pick one option per group per room, include that option's tile and object layers and no other; changing one room's variant weights does not change another room's picks (per-room streams).
11. PG-T11: objects are translated by their room's offset in room then template order; table picks follow the weights over many seeds (each value appears; an all-weight-one table of two values splits within 40% to 60% over 1,000 picks) and are reproducible.
12. PG-T12 (`rooms_reach`): on hand-built maps, the platformer model reaches a ledge `jump_height` up and not one higher, crosses a gap of `jump_distance + dash` empty columns and not one wider, needs headroom for `height`, falls any distance within bounds and nowhere outside them, climbs a two-tile shaft only with `wall_jump`, never climbs a single wall, falls down a 1-wide shaft and slides down beside a wall with `wall_jump` on, and counts steps by breadth-first search; a dead-end drop fails `two_way` and passes without it.
13. PG-T13 (`rooms_reach_rooms`): top-down mode matches `TileMap::reachable` on a map with no-room cells solid; a waypoint inside a wall or falling out of its template is refused, and one in mid-air that lands inside it is accepted; `Movement::None` skips the check; an unreached required room is a reach failure naming it; an unreached optional room is not; waypoints, when present, must all be reached; the start follows rule 24's order.
14. PG-T14 (`rooms_generate`): `generate` on the fixture set and recipe succeeds for at least 95 of seeds 0 to 99, and the number of failing seeds is pinned as a literal (each failure is `NoLayout` with counts that sum to its attempts); every level meets the recipe's counts and `require`, has every required room reachable and a start and exit.
15. PG-T15: generating the same seed twice gives equal digests and summaries; seeds 1, 2 and 3 match pinned golden digests (rule 28).
16. PG-T16: a recipe over a dedicated fixture whose only exit sits behind a ledge one tile higher than `jump_height` returns `NoLayout` after exactly `max_attempts` with the reach count equal to it and the last failure naming a room; sub-seeds follow rule 10.
17. PG-T17: the summary has the documented keys in order and parses as JSON; `sweep` over 0..50 counts successes and failures, reports min, max and total for each statistic and lists failed seeds in order.
18. PG-T18 (`rooms_decor`): a scatter pass only writes open cells matching `on`, never changes `Level::tiles`, and is a pure function of the cell (two levels with the same sub-seed match); an autotile pass writes `first + blob_index(..)` for each solid cell; the hook gets the hook stream and can edit the level.
19. PG-T19 (`rooms_cli`): `linterna rooms generate` with the fixtures prints a summary with the same digest as the library, writes a PNG of the expected size whose start pixel is blue, and exits 1 with the error for an invalid recipe; `rooms sweep --seeds 0..20` prints a report with 20 seeds; `rooms bench --seeds 0..5` prints its figures.
20. PG-T20 (`rooms_one_room`): a recipe with one main step generates one room that is the entrance and the exit, with the start at its `player` spawn, the exit at its waypoint and a positive `path_steps`; the same arena with a waypoint out of jump range fails as a reach failure naming room 0; a recipe with no main step is refused naming `main`.
21. PG-T21 (`rooms_one_way`): on hand-built maps a wall-to-wall row of ledges is jumped through from below with the same rise a solid ledge needs and not one less, and dropped through from above, where a solid row blocks both; the cell above a ledge is a node and catches a fall, a cell inside it is not, a tall player fits with its head in it, and top-down treats it as open. `one_way_tiles` is read from the map (string or int) or the tileset; a bad id or a one-way seal tile is refused naming the property, and an edge closed only by a ledge is open. A generated arena keeps ledges as non-solid tiles with their id, reaches a waypoint above a wall-to-wall ledge that fails as solid, scatters no decoration on a ledge but treats it as floor, and draws it tan in the preview. The golden digests of PG-T15 are unchanged.
