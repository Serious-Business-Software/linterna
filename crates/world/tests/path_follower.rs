//! Tests walking a found tile path at a fixed speed.

use fixed::{Fx, Vec2Fx, WorldPos};
use world::{Chunk, ChunkCoord, PathFollower, PathLimits, Tile, TileCoord, TileMap, find_path};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn quarter() -> Fx {
    Fx::ONE / Fx::from_int(4)
}

#[test]
fn a_follower_skips_the_start_that_find_path_includes() {
    let map = TileMap::new(0, 0, empty);
    let path = find_path(&map, tile(0, 0), tile(2, 0), PathLimits { max_nodes: 64 }).unwrap();
    assert_eq!(path[0], tile(0, 0), "find_path keeps its start");
    let follower = PathFollower::new(path);
    assert_eq!(&follower[..], &[tile(1, 0), tile(2, 0)]);
    assert_eq!(follower.goal(), Some(tile(2, 0)));
    assert_eq!(PathFollower::new(vec![tile(4, 4)]).goal(), None);
    assert!(PathFollower::default().is_empty());
}

#[test]
fn a_follower_walks_at_its_speed_and_snaps_onto_each_tile() {
    let mut follower = PathFollower::new(vec![tile(0, 0), tile(1, 0), tile(1, 1)]);
    let mut pos = tile(0, 0).center();
    let mut ticks = 0;
    while let Some(step) = follower.step(pos, quarter()) {
        assert!(step.heading != Vec2Fx::ZERO);
        pos = step.pos;
        ticks += 1;
        if ticks == 2 {
            let x = tile(0, 0).center() + Vec2Fx::new(quarter() * Fx::from_int(2), Fx::ZERO);
            assert_eq!(pos, x, "halfway to the next tile");
        }
        if ticks == 4 {
            assert_eq!(pos, tile(1, 0).center(), "snapped onto the tile");
            assert!(step.reached);
            assert_eq!(&follower[..], &[tile(1, 1)]);
        }
    }
    assert_eq!(ticks, 8);
    assert_eq!(pos, tile(1, 1).center());
    assert!(follower.is_empty());
    assert_eq!(follower.step(pos, quarter()), None);
}

#[test]
fn a_follower_is_the_same_walk_every_time() {
    let walk = || {
        let mut follower = PathFollower::new(vec![tile(0, 0), tile(1, 1), tile(2, 1), tile(3, 2)]);
        let mut pos = WorldPos::from_units(Fx::ONE / Fx::from_int(3), Fx::ONE / Fx::from_int(7));
        let mut trail = Vec::new();
        while let Some(step) = follower.step(pos, Fx::ONE / Fx::from_int(5)) {
            pos = step.pos;
            trail.push(pos);
        }
        trail
    };
    assert_eq!(walk(), walk());
    assert_eq!(walk().last(), Some(&tile(3, 2).center()));
}

#[test]
fn long_walk_exposes_only_unvisited_tiles_through_clone_and_save() {
    let path: Vec<_> = (0..1025).map(|x| tile(x, 0)).collect();
    let mut follower = PathFollower::new(path.clone());
    let mut pos = path[0].center();
    for i in 1..path.len() {
        if i == 513 {
            let bytes = serde_json::to_vec(&follower).unwrap();
            assert_eq!(bytes, serde_json::to_vec(&path[i..]).unwrap());
            let restored: PathFollower = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(restored, follower.clone());
            assert_eq!(&restored[..], &path[i..]);
            follower = restored;
        }
        let step = follower.step(pos, Fx::ONE).unwrap();
        pos = step.pos;
        assert!(step.reached);
        assert_eq!(pos, path[i].center());
        assert_eq!(&follower[..], &path[i + 1..]);
    }
    assert_eq!(follower.goal(), None);
    assert_eq!(serde_json::to_string(&follower).unwrap(), "[]");
}
