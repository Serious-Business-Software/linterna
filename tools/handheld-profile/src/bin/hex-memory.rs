//! Bytes requested by one search with a warmed map. No heap sampling during the search.
use handheld::fixed::Fx;
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use world::{Chunk, Hex, HexGrid, HexOffset, HexOrientation, Tile, TileMap, hex_move_range};

#[global_allocator]
static ALLOC: &StatsAlloc<std::alloc::System> = &INSTRUMENTED_SYSTEM;

fn main() {
    let map = TileMap::new(0, 1, |_, _| Chunk::filled(Tile::EMPTY)).with_chunk_cache(1024);
    let grid = HexGrid::new(
        HexOrientation::FlatTop,
        HexOffset::Even,
        Fx::from_int(32),
        Fx::from_int(28),
    );
    let dump = std::env::args().any(|arg| arg == "--dump");
    for (n, blocked) in [
        (8, false),
        (32, false),
        (64, false),
        (128, false),
        (64, true),
    ] {
        let run = || hex_move_range(&map, grid, Hex::new(-3, 7), n, |_| (!blocked).then_some(1));
        drop(run());
        let scope = Region::new(ALLOC);
        let range = run();
        let stats = scope.change();
        if dump {
            for (at, cost) in range.cells() {
                println!("{at:?} {cost} {:?}", range.path_to(at).unwrap());
            }
        } else {
            println!(
                "{n},{blocked},{},{},{},{}",
                range.cells().count(),
                stats.bytes_allocated,
                stats.bytes_allocated - stats.bytes_deallocated,
                stats.allocations + stats.reallocations
            );
        }
    }
}
