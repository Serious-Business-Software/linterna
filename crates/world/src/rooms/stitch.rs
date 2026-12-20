//! The level and stitching rooms into it (contract rules 13 to 17).

use std::collections::BTreeMap;

use fixed::{Fx, Rng};

use super::graph::pick_weighted;
use super::{GraphNode, ObjectKind, Placement, Recipe, RoomLink, TemplateSet};
use crate::import::PropertyMap;
use crate::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileRect};

/// The variant stream of room `node` is `VARIANT_STREAM + node` (rule 10).
pub const VARIANT_STREAM: u32 = 0x100;
/// The table stream of room `node` is `TABLE_STREAM + node` (rule 10).
pub const TABLE_STREAM: u32 = 0x1_0000;

/// One room of the level, in node order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedRoom {
    pub node: u32,
    pub template: String,
    pub tag: String,
    pub rect: TileRect,
    pub parent: Option<u32>,
    pub depth: u32,
    pub required: bool,
    pub main_path: bool,
    /// The option chosen for each variant group.
    pub variants: BTreeMap<String, String>,
}

/// A spawn, loot point or marker in level tiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedObject {
    pub room: u32,
    pub kind: ObjectKind,
    pub class: String,
    pub name: String,
    pub x: Fx,
    pub y: Fx,
    pub width: Fx,
    pub height: Fx,
    /// The object's table's choice, when it names a table.
    pub pick: Option<String>,
    pub properties: PropertyMap,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LevelStats {
    pub rooms: u32,
    pub rooms_by_tag: BTreeMap<String, u32>,
    pub main_rooms: u32,
    pub dead_ends: u32,
    pub max_depth: u32,
    /// Moves from the start to the exit; `None` without a movement check.
    pub path_steps: Option<u32>,
    pub reachable_cells: u32,
    pub attempts: u32,
}

/// A generated level: chunked tile maps, rooms, links and objects.
#[derive(Clone, Debug)]
pub struct Level {
    pub seed: u32,
    pub attempt: u32,
    pub sub_seed: u32,
    pub recipe: String,
    pub bounds: TileRect,
    /// The collision map: `solid` and `opaque` on every non-empty tile, except one-way ledges,
    /// which are neither (a game treats a non-solid, non-empty tile here as a ledge).
    pub tiles: TileMap,
    /// Art layers by name.
    pub layers: BTreeMap<String, TileMap>,
    pub rooms: Vec<PlacedRoom>,
    pub links: Vec<RoomLink>,
    pub objects: Vec<PlacedObject>,
    pub start: Option<TileCoord>,
    pub exit: Option<TileCoord>,
    pub stats: LevelStats,
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

/// Stitches placed rooms into a level (rules 13 to 17): tiles, seals over unused doors, chosen
/// variants, translated objects and table picks. `start`, `exit` and most stats are left for the
/// traversability check and `generate`.
pub fn stitch(
    recipe: &Recipe,
    templates: &TemplateSet,
    graph: &[GraphNode],
    placed: &[Placement],
    links: &[RoomLink],
    [seed, attempt, sub_seed]: [u32; 3],
) -> Level {
    let mut tiles = TileMap::new(seed, 0, empty);
    let mut layers: BTreeMap<String, TileMap> = BTreeMap::new();
    let (mut rooms, mut objects) = (Vec::new(), Vec::new());
    let (mut min, mut max) = ([i32::MAX; 2], [i32::MIN; 2]);
    for (node, (n, p)) in graph.iter().zip(placed).enumerate() {
        let t = &templates.templates()[p.template];
        let mut rng = Rng::with_stream(sub_seed, VARIANT_STREAM.wrapping_add(node as u32));
        let mut variants = BTreeMap::new();
        let mut groups: BTreeMap<&str, Vec<(&str, u32)>> = BTreeMap::new();
        for ((group, option), &weight) in &t.variant_weights {
            groups.entry(group).or_default().push((option, weight));
        }
        for (group, options) in groups {
            let weights: Vec<u32> = options.iter().map(|o| o.1).collect();
            let chosen = options[pick_weighted(&mut rng, &weights)].0;
            variants.insert(group.to_owned(), chosen.to_owned());
        }
        let chosen = |v: &Option<(String, String)>| {
            v.as_ref().is_none_or(|(g, o)| variants.get(g) == Some(o))
        };
        let [ox, oy] = [p.rect.min.x, p.rect.min.y];
        let at = |i: usize| TileCoord {
            x: ox + (i as u32 % t.size[0]) as i32,
            y: oy + (i as u32 / t.size[0]) as i32,
        };
        for layer in t.layers.iter().filter(|l| chosen(&l.variant)) {
            let (map, solid) = match layer.collision {
                true => (&mut tiles, true),
                false => (
                    layers
                        .entry(layer.name.clone())
                        .or_insert_with(|| TileMap::new(seed, 0, empty)),
                    false,
                ),
            };
            for (i, &id) in layer.tiles.iter().enumerate().filter(|(_, id)| **id != 0) {
                // A one-way ledge never replaces a solid tile; a solid tile replaces a ledge.
                let solid = solid && !t.one_way.contains(&id);
                if layer.collision && !solid && map.get(at(i)).solid {
                    continue;
                }
                map.set(
                    at(i),
                    Tile {
                        id,
                        solid,
                        opaque: solid,
                    },
                );
            }
        }
        let seal = Tile {
            id: t.seal_tile,
            solid: true,
            opaque: true,
        };
        for (door, _) in t.doors.iter().zip(&p.used).filter(|(_, used)| !**used) {
            for [x, y] in t.door_cells(door) {
                tiles.set(
                    TileCoord {
                        x: ox + x as i32,
                        y: oy + y as i32,
                    },
                    seal,
                );
            }
        }
        let mut table_rng = Rng::with_stream(sub_seed, TABLE_STREAM.wrapping_add(node as u32));
        for o in t.objects.iter().filter(|o| chosen(&o.variant)) {
            let pick = o.table.as_ref().map(|name| {
                let entries = &recipe.tables[name];
                let weights: Vec<u32> = entries.iter().map(|e| e.weight).collect();
                entries[pick_weighted(&mut table_rng, &weights)]
                    .value
                    .clone()
            });
            objects.push(PlacedObject {
                room: node as u32,
                kind: o.kind,
                class: o.class.clone(),
                name: o.name.clone(),
                x: o.x.add(Fx::from_int(ox)),
                y: o.y.add(Fx::from_int(oy)),
                width: o.width,
                height: o.height,
                pick,
                properties: o.properties.clone(),
            });
        }
        min = [min[0].min(ox), min[1].min(oy)];
        max = [
            max[0].max(ox + t.size[0] as i32),
            max[1].max(oy + t.size[1] as i32),
        ];
        rooms.push(PlacedRoom {
            node: node as u32,
            template: t.id.clone(),
            tag: n.tag.clone(),
            rect: p.rect,
            parent: n.parent,
            depth: n.depth,
            required: n.required,
            main_path: n.main_path,
            variants,
        });
    }
    let size = [max[0].abs_diff(min[0]), max[1].abs_diff(min[1])];
    Level {
        seed,
        attempt,
        sub_seed,
        recipe: recipe.name.clone(),
        bounds: TileRect {
            min: TileCoord {
                x: min[0],
                y: min[1],
            },
            size,
        },
        tiles,
        layers,
        rooms,
        links: links.to_vec(),
        objects,
        start: None,
        exit: None,
        stats: LevelStats::default(),
    }
}
