use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileRect, distance_field};

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: false,
};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

/// The cost of one legal step between neighbours: 10 straight, 14 diagonal.
fn step_cost(a: TileCoord, b: TileCoord) -> u32 {
    if a.x != b.x && a.y != b.y { 14 } else { 10 }
}

/// Every step a follower takes lies on a shortest route: the neighbour's cost plus the step equals the tile's cost.
#[test]
fn every_next_step_lies_on_a_shortest_route() {
    // A field of scattered walls, from a fixed pattern so the test is deterministic.
    let mut map = TileMap::new(0, 0, empty);
    let mut state: u32 = 12345;
    for y in 0..24 {
        for x in 0..24 {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            if (state >> 16).is_multiple_of(4) && (x, y) != (0, 0) {
                map.set(tile(x, y), WALL);
            }
        }
    }
    let area = TileRect {
        min: tile(0, 0),
        size: [24, 24],
    };
    let field = distance_field(&map, &[tile(0, 0)], area, 10_000);
    let mut checked = 0;
    for y in 0..24 {
        for x in 0..24 {
            let at = tile(x, y);
            let Some(cost) = field.cost(at) else { continue };
            if cost == 0 {
                continue;
            }
            let next = field
                .next_step(at)
                .expect("a reached tile that is not a target has a next step");
            let next_cost = field.cost(next).expect("the next step is reached");
            assert_eq!(
                next_cost + step_cost(at, next),
                cost,
                "{at:?} (cost {cost}) steps to {next:?} (cost {next_cost})"
            );
            checked += 1;
        }
    }
    assert!(
        checked > 100,
        "the pattern leaves enough reachable tiles ({checked})"
    );
}
