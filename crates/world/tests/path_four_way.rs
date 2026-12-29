use world::{
    Chunk, ChunkCoord, PathError, PathLimits, PathMoves, Tile, TileCoord, TileMap, find_path,
    find_path_with,
};

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn map(walls: &[TileCoord]) -> TileMap {
    let mut map = TileMap::new(0, 0, empty);
    for &w in walls {
        map.set(w, WALL);
    }
    map
}

const ROOMY: PathLimits = PathLimits { max_nodes: 10_000 };

fn axis_steps(path: &[TileCoord]) -> bool {
    path.windows(2).all(|w| w[0].manhattan(w[1]) == 1)
}

#[test]
fn eight_way_stays_the_default() {
    assert_eq!(PathMoves::default(), PathMoves::Eight);
    let walls = [at(1, 0), at(1, 1), at(2, 3)];
    let map = map(&walls);
    for to in [at(3, 2), at(-2, 4), at(4, -1)] {
        assert_eq!(
            find_path_with(&map, at(0, 0), to, ROOMY, PathMoves::Eight),
            find_path(&map, at(0, 0), to, ROOMY)
        );
    }
    let diagonal = find_path(&self::map(&[]), at(0, 0), at(3, 3), ROOMY).unwrap();
    assert_eq!(diagonal.len(), 4);
    assert!(!axis_steps(&diagonal));
}

#[test]
fn four_way_paths_step_only_along_the_axes() {
    let open = map(&[]);
    for to in [at(3, 2), at(-4, 1), at(0, -5), at(2, 2)] {
        let path = find_path_with(&open, at(0, 0), to, ROOMY, PathMoves::Four).unwrap();
        assert_eq!(path.len(), at(0, 0).manhattan(to) as usize + 1);
        assert!(axis_steps(&path), "{path:?}");
        assert_eq!((path[0], *path.last().unwrap()), (at(0, 0), to));
        assert_eq!(
            find_path_with(&open, at(0, 0), to, ROOMY, PathMoves::Four).unwrap(),
            path
        );
    }
}

#[test]
fn four_way_paths_go_around_walls_and_keep_the_errors() {
    let walls: Vec<TileCoord> = (-2..=2).map(|y| at(1, y)).collect();
    let map = map(&walls);
    let path = find_path_with(&map, at(0, 0), at(2, 0), ROOMY, PathMoves::Four).unwrap();
    assert!(axis_steps(&path));
    assert!(path.iter().all(|t| !walls.contains(t)));
    // Up three past the wall's end, across two and down three.
    assert_eq!(path.len(), 9);
    let search = |from, to, max_nodes| {
        find_path_with(&map, from, to, PathLimits { max_nodes }, PathMoves::Four)
    };
    assert_eq!(
        search(at(1, 0), at(0, 0), 100),
        Err(PathError::BlockedStart)
    );
    assert_eq!(search(at(0, 0), at(1, 1), 100), Err(PathError::BlockedGoal));
    assert_eq!(search(at(0, 0), at(9, 0), 3), Err(PathError::TooFar));
    assert_eq!(search(at(0, 0), at(0, 0), 0), Ok(vec![at(0, 0)]));
}

#[test]
fn a_diagonal_gap_is_closed_to_four_way_moves() {
    // Two walls touching at a corner leave (0, 0) and (1, 1) diagonal neighbours with no way
    // between them along the axes except around.
    let map = map(&[at(1, 0), at(0, 1)]);
    let path = find_path_with(&map, at(0, 0), at(1, 1), ROOMY, PathMoves::Four);
    let enclosed = [at(-1, 0), at(0, -1)];
    let boxed = {
        let mut walls = vec![at(1, 0), at(0, 1)];
        walls.extend(enclosed);
        self::map(&walls)
    };
    assert!(path.is_ok());
    assert_eq!(
        find_path_with(&boxed, at(0, 0), at(1, 1), ROOMY, PathMoves::Four),
        Err(PathError::Unreachable)
    );
}

#[test]
fn four_way_skips_diagonal_chunk_generation_at_a_corner() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static CORNER: AtomicBool = AtomicBool::new(false);
    fn track(seed: u32, c: ChunkCoord) -> Chunk {
        if c.x == -1 && c.y == -1 {
            CORNER.store(true, Ordering::Relaxed);
        }
        empty(seed, c)
    }
    for moves in [PathMoves::Four, PathMoves::Eight] {
        CORNER.store(false, Ordering::Relaxed);
        let map = TileMap::new(0, 0, track);
        let path = find_path_with(&map, at(0, 0), at(1, 0), ROOMY, moves).unwrap();
        assert_eq!(path, [at(0, 0), at(1, 0)]);
        assert_eq!(CORNER.load(Ordering::Relaxed), moves == PathMoves::Eight);
    }
}
