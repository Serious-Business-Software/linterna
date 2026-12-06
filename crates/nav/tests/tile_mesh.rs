use nav::{NavError, tile_mesh};
use world::{Tile, TileCoord, TileMap};

fn empty(_seed: u32, _chunk: world::ChunkCoord) -> world::Chunk {
    world::Chunk::filled(Tile::EMPTY)
}

fn solid(_seed: u32, _chunk: world::ChunkCoord) -> world::Chunk {
    world::Chunk::filled(Tile {
        id: 1,
        solid: true,
        opaque: true,
    })
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

#[test]
fn an_open_three_by_two_region_merges_into_one_polygon() {
    let map = TileMap::new(1, 1, empty);
    let mesh = tile_mesh(&map, tile(0, 0), tile(2, 1)).unwrap();
    assert_eq!(mesh.polygon_count(), 1);
    assert!(mesh.polygons[0].vertices.len() >= 4);
    let unit = 65536i128 * 65536;
    assert_eq!(mesh.polygon_areas2().iter().sum::<i128>(), 12 * unit);
}

#[test]
fn a_solid_cell_is_left_out_and_becomes_a_hole() {
    let mut map = TileMap::new(1, 1, empty);
    map.set(
        tile(1, 1),
        Tile {
            id: 1,
            solid: true,
            opaque: true,
        },
    );
    let mesh = tile_mesh(&map, tile(0, 0), tile(2, 2)).unwrap();
    let unit = 65536i128 * 65536;
    assert_eq!(mesh.polygon_areas2().iter().sum::<i128>(), 16 * unit);
    assert!(mesh.polygon_count() >= 4);
    assert!(!mesh.portals.is_empty());
}

#[test]
fn a_fully_solid_region_is_empty() {
    let map = TileMap::new(1, 1, solid);
    assert_eq!(
        tile_mesh(&map, tile(0, 0), tile(3, 3)),
        Err(NavError::Empty)
    );
}

#[test]
fn an_inverted_region_is_rejected() {
    let map = TileMap::new(1, 1, empty);
    assert_eq!(
        tile_mesh(&map, tile(2, 2), tile(1, 1)),
        Err(NavError::Empty)
    );
}

#[test]
fn a_wall_of_solid_cells_keeps_both_sides_connected_around_its_end() {
    let mut map = TileMap::new(1, 1, empty);
    for y in 0..3 {
        map.set(
            tile(2, y),
            Tile {
                id: 1,
                solid: true,
                opaque: true,
            },
        );
    }
    let mesh = tile_mesh(&map, tile(0, 0), tile(4, 4)).unwrap();
    let unit = 65536i128 * 65536;
    assert_eq!(mesh.polygon_areas2().iter().sum::<i128>(), 44 * unit);
    assert!(mesh.portals.len() >= 2);
}
