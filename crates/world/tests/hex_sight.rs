use fixed::Fx;
use world::{
    Chunk, ChunkCoord, Hex, HexGrid, HexOffset, HexOrientation, Tile, TileMap, hex_line_of_sight,
    hex_visible,
};

fn hex(q: i32, r: i32) -> Hex {
    Hex::new(q, r)
}

fn grid() -> HexGrid {
    HexGrid::new(
        HexOrientation::PointyTop,
        HexOffset::Odd,
        Fx::from_int(28),
        Fx::from_int(32),
    )
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn map(walls: &[Hex]) -> TileMap {
    let mut map = TileMap::new(0, 0, empty);
    for &wall in walls {
        map.set(grid().to_offset(wall), WALL);
    }
    map
}

fn opaque(tile: Tile) -> bool {
    tile.opaque
}

#[test]
fn lines_step_one_neighbour_at_a_time() {
    assert_eq!(
        hex(0, 0).line_to(hex(3, 0)),
        vec![hex(0, 0), hex(1, 0), hex(2, 0), hex(3, 0)]
    );
    assert_eq!(hex(2, -1).line_to(hex(2, -1)), vec![hex(2, -1)]);
    for a in hex(0, 0).within(3) {
        for b in hex(1, -1).within(4) {
            let line = a.line_to(b);
            assert_eq!(line.len(), a.distance(b) as usize + 1);
            assert_eq!((line[0], *line.last().unwrap()), (a, b));
            assert!(line.windows(2).all(|w| w[0].distance(w[1]) == 1));
            let mut back = b.line_to(a);
            back.reverse();
            assert_eq!(back, line, "{a:?} to {b:?}");
        }
    }
}

#[test]
fn a_line_along_an_edge_takes_a_fixed_side() {
    assert_eq!(
        hex(0, 0).line_to(hex(2, -1)),
        vec![hex(0, 0), hex(1, 0), hex(2, -1)]
    );
    assert_eq!(
        hex(-3, 0).line_to(hex(3, -3)),
        hex(-3, 0).line_to(hex(3, -3))
    );
}

#[test]
fn sight_along_an_edge_needs_only_one_side_open() {
    let target = hex(2, -1);
    let open = map(&[]);
    assert!(hex_line_of_sight(&open, grid(), hex(0, 0), target, &opaque));
    let one = map(&[hex(1, 0)]);
    assert!(hex_line_of_sight(&one, grid(), hex(0, 0), target, &opaque));
    let other = map(&[hex(1, -1)]);
    assert!(hex_line_of_sight(
        &other,
        grid(),
        hex(0, 0),
        target,
        &opaque
    ));
    let both = map(&[hex(1, 0), hex(1, -1)]);
    assert!(!hex_line_of_sight(
        &both,
        grid(),
        hex(0, 0),
        target,
        &opaque
    ));
}

#[test]
fn sight_is_symmetric_and_sees_walls() {
    let walls = [hex(1, 0), hex(-1, 2), hex(0, -2), hex(2, 1), hex(-2, 0)];
    let map = map(&walls);
    for a in hex(0, 0).within(3) {
        for b in hex(0, 0).within(3) {
            assert_eq!(
                hex_line_of_sight(&map, grid(), a, b, &opaque),
                hex_line_of_sight(&map, grid(), b, a, &opaque),
                "{a:?} and {b:?}"
            );
        }
    }
    assert!(hex_line_of_sight(
        &map,
        grid(),
        hex(0, 0),
        hex(1, 0),
        &opaque
    ));
    assert!(hex_line_of_sight(
        &map,
        grid(),
        hex(1, 0),
        hex(1, 0),
        &opaque
    ));
}

#[test]
fn a_wall_hides_the_cells_straight_behind_it() {
    let eye = hex(0, 0);
    assert_eq!(hex_visible(&map(&[]), grid(), eye, 3, &opaque).len(), 37);
    let seen = hex_visible(&map(&[hex(1, 0)]), grid(), eye, 3, &opaque);
    assert!(seen.windows(2).all(|w| w[0] < w[1]));
    assert!(seen.binary_search(&hex(1, 0)).is_ok());
    assert!(seen.binary_search(&hex(2, 0)).is_err());
    assert!(seen.binary_search(&hex(3, 0)).is_err());
    assert!(seen.binary_search(&hex(2, -1)).is_ok());
    assert!(seen.binary_search(&hex(-3, 0)).is_ok());
    let hidden: Vec<Hex> = eye
        .within(3)
        .into_iter()
        .filter(|h| seen.binary_search(h).is_err())
        .collect();
    assert_eq!(hidden, vec![hex(2, 0), hex(2, 1), hex(3, -1), hex(3, 0)]);
    assert_eq!(hex_visible(&map(&[]), grid(), eye, 0, &opaque), vec![eye]);
}

#[test]
fn distant_targets_stop_at_the_first_wall_on_each_side() {
    let eye = hex(0, 0);
    let map = map(&[hex(1, 0), hex(1, -1)]);
    let calls = std::cell::Cell::new(0);
    let check = |tile: Tile| {
        calls.set(calls.get() + 1);
        tile.opaque
    };
    for target in [eye, hex(1, 0)] {
        assert!(hex_line_of_sight(&map, grid(), eye, target, &check));
    }
    assert_eq!(calls.get(), 0);
    assert!(!hex_line_of_sight(
        &map,
        grid(),
        eye,
        hex(100_000, -50_000),
        &check
    ));
    assert_eq!(calls.get(), 2);
}

#[test]
fn visibility_handles_wide_interpolation_near_coordinate_limits() {
    let map = TileMap::new(0, 0, |_, _| Chunk::filled(WALL));
    let a = hex(i32::MIN, 0);
    let b = hex(i32::MAX, 0);
    assert!(!hex_line_of_sight(&map, grid(), a, b, &opaque));
    assert!(!hex_line_of_sight(&map, grid(), b, a, &opaque));
}
