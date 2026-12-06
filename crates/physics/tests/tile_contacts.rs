//! Contacts against bounded tile occupancy and the world tile-map adapter.

use physics::*;
use world::{Chunk, ChunkCoord, Tile, TileMap};

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn circle(center: Vec2Fx, radius: Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn boxed(center: Vec2Fx) -> Convex {
    place_shape(
        &ConvexShape::Box {
            half_extents: Vec2Fx::new(half(), half()),
        },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn wall() -> Tile {
    Tile {
        id: 1,
        solid: true,
        opaque: true,
    }
}

fn opaque_only() -> Tile {
    Tile {
        id: 2,
        solid: false,
        opaque: true,
    }
}

fn generate(_seed: u32, coord: ChunkCoord) -> Chunk {
    let mut chunk = Chunk::filled(Tile::EMPTY);
    if coord == (ChunkCoord { x: 0, y: 0 }) {
        let _ = chunk.set([0, 0], wall());
        let _ = chunk.set([1, 0], opaque_only());
        let _ = chunk.set([3, 2], wall());
    }
    if coord == (ChunkCoord { x: -1, y: -1 }) {
        let _ = chunk.set([15, 15], wall());
    }
    chunk
}

#[test]
fn tile_geometry_uses_unit_cells_across_negative_and_chunk_coordinates() {
    let origin = tile(0, 0);
    assert_eq!(tile_center(origin), Vec2Fx::new(half(), half()));
    assert_eq!(tile_bounds(origin), (Vec2Fx::ZERO, v(1, 1)));
    let negative = tile(-1, -1);
    assert_eq!(
        tile_center(negative),
        Vec2Fx::new(half().neg(), half().neg())
    );
    assert_eq!(tile_bounds(negative), (v(-1, -1), Vec2Fx::ZERO));
    let shape = tile_shape(tile(4, -2));
    assert_eq!(
        shape.bounds(),
        (v(4, -2), Vec2Fx::new(Fx::from_int(5), Fx::from_int(-1)))
    );
}

#[test]
fn contacts_report_each_solid_tile_and_ignore_holes() {
    let solid = vec![tile(0, 0), tile(1, 0), tile(-1, -1)];
    let moving = boxed(Vec2Fx::new(Fx(49_152), Fx(65_536)));
    let contacts = tile_contacts(&moving, &solid);
    assert_eq!(contacts.len(), 2);
    assert_eq!(contacts[0].tile, tile(0, 0));
    assert_eq!(contacts[1].tile, tile(1, 0));
    assert_eq!(contacts[0].contact.normal, v(0, 1));
    assert_eq!(contacts[0].contact.depth, half());
    assert_eq!(contacts[1].contact.normal, v(-1, 0));
    assert_eq!(contacts[1].contact.depth, Fx(16_384));

    let touching = circle(Vec2Fx::new(half(), half().add(Fx::ONE)), half());
    let contacts = tile_contacts(&touching, &solid);
    assert_eq!(contacts.len(), 1);
    assert_eq!(contacts[0].tile, tile(0, 0));
    assert_eq!(contacts[0].contact.depth, Fx::ZERO);

    let hole = boxed(Vec2Fx::new(Fx::from_int(5), Fx::from_int(5)));
    assert!(tile_contacts(&hole, &solid).is_empty());
    assert!(!tile_overlaps_solid(&hole, &solid));
}

#[test]
fn the_world_adapter_reads_only_solid_tiles_in_sorted_bounds() {
    let map = TileMap::new(7, 3, generate);
    let bounds = TileRect {
        min: tile(-1, -1),
        size: [5, 4],
    };
    let shape = tile_map_shape(&map, bounds);
    let ColliderShape::TileMap {
        bounds: read,
        ref solid,
    } = shape
    else {
        panic!("tile map shape");
    };
    assert_eq!(read, bounds);
    assert_eq!(solid.as_slice(), &[tile(-1, -1), tile(0, 0), tile(3, 2)]);
    assert_eq!(read_tile_map(&map, bounds), solid.clone());

    let view = TileMapCollider::from_shape(&shape).expect("tile view");
    assert_eq!(
        view.contacts(&boxed(Vec2Fx::new(half(), half())))
            .iter()
            .filter(|entry| entry.contact.depth > Fx::ZERO)
            .count(),
        1
    );
    assert!(view.overlaps(&circle(Vec2Fx::new(half(), Fx(-16_384)), half())));
    assert!(!view.overlaps(&boxed(Vec2Fx::new(Fx(98_304), Fx::ZERO))));
}

#[test]
fn overlapping_tile_contacts_choose_the_deepest_then_the_lowest_tile() {
    let solid = vec![tile(0, 0), tile(1, 0)];
    let view = TileMapCollider::new(
        TileRect {
            min: tile(0, 0),
            size: [2, 1],
        },
        &solid,
    );
    let shallow = boxed(Vec2Fx::new(Fx(49_152), Fx(65_536)));
    assert_eq!(
        view.contact(&shallow).map(|entry| entry.tile),
        Some(tile(0, 0))
    );
    let deep = boxed(Vec2Fx::new(Fx(65_536), Fx(65_536)));
    assert_eq!(
        view.contact(&deep).map(|entry| entry.tile),
        Some(tile(0, 0))
    );
}
