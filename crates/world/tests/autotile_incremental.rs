use std::collections::BTreeMap;

use fixed::rand;
use world::{
    AutoTileMask, AutoTileRules, AutotileLayer, Chunk, ChunkCoord, TerrainId, TerrainRule, Tile,
    TileCoord, TileMap,
};

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn edge_variants() -> BTreeMap<u8, u16> {
    (0..16)
        .map(|index| (index, 100 + u16::from(index)))
        .collect()
}

fn rules() -> AutoTileRules {
    let mut rules = AutoTileRules::new(AutoTileMask::Edge);
    rules.add_terrain(
        1,
        TerrainRule::new(edge_variants())
            .connects(2)
            .flags(true, false),
    );
    rules.add_terrain(
        2,
        TerrainRule::new(edge_variants())
            .connects(1)
            .flags(false, true),
    );
    rules.add_terrain(3, TerrainRule::new(edge_variants()));
    rules
}

fn incremental(edits: &[(TileCoord, Option<TerrainId>)]) -> (AutotileLayer, TileMap) {
    let mut layer = AutotileLayer::new(rules());
    let mut map = TileMap::new(0, 0, empty);
    for &(coord, terrain) in edits {
        layer.set_terrain(&mut map, coord, terrain);
    }
    (layer, map)
}

fn full(final_terrain: &BTreeMap<TileCoord, TerrainId>) -> (AutotileLayer, TileMap) {
    let mut layer = AutotileLayer::new(rules());
    let mut map = TileMap::new(0, 0, empty);
    layer.replace_terrain(&mut map, final_terrain.clone());
    layer.apply(&mut map);
    (layer, map)
}

#[test]
fn incremental_edits_match_a_full_recompute_after_seeded_random_edits() {
    let mut edits = Vec::new();
    let mut terrain = BTreeMap::new();
    for i in 0..40 {
        let coord = at(i % 8 - 4, i / 8 - 2);
        let id = (i % 2 + 1) as u16;
        edits.push((coord, Some(id)));
        terrain.insert(coord, id);
    }
    let (mut layer, mut map) = incremental(&edits);
    let mut seed = 0x51ed_1234;
    for step in 0..240u32 {
        seed = rand(seed, step, 7, 3);
        let x = (rand(seed, step, 1, 1) % 12) as i32 - 6;
        let y = (rand(seed, step, 2, 1) % 10) as i32 - 5;
        let coord = at(x, y);
        let choice = rand(seed, step, 3, 1) % 4;
        let terrain_id = match choice {
            0 => None,
            1 => Some(1),
            2 => Some(2),
            _ => Some(3),
        };
        layer.set_terrain(&mut map, coord, terrain_id);
        match terrain_id {
            Some(id) => {
                terrain.insert(coord, id);
            }
            None => {
                terrain.remove(&coord);
            }
        }
    }
    let (full_layer, full_map) = full(&terrain);
    assert_eq!(layer.terrain_map(), full_layer.terrain_map());
    assert_eq!(map.diff(), full_map.diff());
    assert_eq!(map.get(at(0, 0)), full_map.get(at(0, 0)));
}

#[test]
fn connected_terrains_treat_each_other_as_the_same() {
    let mut layer = AutotileLayer::new(rules());
    let mut map = TileMap::new(0, 0, empty);
    layer.set_terrain(&mut map, at(0, 0), Some(1));
    layer.set_terrain(&mut map, at(1, 0), Some(2));
    layer.set_terrain(&mut map, at(0, 1), Some(3));
    assert_eq!(map.get(at(0, 0)).id, 100 + 2);
    assert_eq!(map.get(at(1, 0)).id, 100 + 8);
    assert_eq!(map.get(at(0, 1)).id, 100);
    assert!(map.get(at(0, 0)).solid);
    assert!(!map.get(at(0, 0)).opaque);
    assert!(map.get(at(1, 0)).opaque);
    assert!(!map.get(at(1, 0)).solid);
}

#[test]
fn replacing_the_terrain_layer_clears_cells_that_lose_terrain() {
    let mut layer = AutotileLayer::new(rules());
    let mut map = TileMap::new(0, 0, empty);
    layer.set_terrain(&mut map, at(2, 2), Some(1));
    layer.set_terrain(&mut map, at(3, 2), Some(1));
    assert_ne!(map.get(at(2, 2)), Tile::EMPTY);
    let mut next = BTreeMap::new();
    next.insert(at(5, 5), 2);
    layer.replace_terrain(&mut map, next);
    assert_eq!(map.get(at(2, 2)), Tile::EMPTY);
    assert_eq!(map.get(at(3, 2)), Tile::EMPTY);
    assert_eq!(map.get(at(5, 5)).id, 100);
}
