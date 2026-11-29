use fixed::{Fx, WorldPos};
use sim::grid::{CELL_SHIFT, Grid, build_grid, cell_of};
use sim::{load_scenario, spawn_world};

fn world(capacity: u32, size: [u32; 2]) -> sim::World {
    let mut v: serde_json::Value = serde_json::from_str(include_str!("data/minimal.json")).unwrap();
    v["capacity"] = capacity.into();
    v["arena"]["size_chunks"] = serde_json::json!(size);
    spawn_world(&load_scenario(&v.to_string()).unwrap().validate().unwrap())
}

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn one_chunk_arena_is_512_cells_wide() {
    let w = world(1, [1, 1]);
    let mut g = Grid::default();
    build_grid(&w, &mut g);
    assert_eq!((g.width, g.height), (512, 512));
    assert_eq!(CELL_SHIFT, 17);
    assert_eq!(g.cell_start.len(), 512 * 512);
}

#[test]
fn keys_sort_by_cell_then_id_and_ranges_match() {
    let mut w = world(4, [1, 1]);
    // Ids 3 and 1 share cell 0, id 0 is in cell 5 (x = 10 units, y = 0), id 2 is dead.
    w.horde.set_pos(3, at(0, 0));
    w.horde.set_pos(1, at(1, 1));
    w.horde.set_pos(0, at(10, 1));
    w.horde.set_pos(2, at(300, 300));
    w.horde.state[2] = 0;
    let mut g = Grid::default();
    build_grid(&w, &mut g);
    let ids: Vec<u32> = g.keys.iter().map(|k| *k as u32).collect();
    assert_eq!(ids, vec![1, 3, 0, 2]);
    assert_eq!(cell_of(&w.params, w.horde.pos(0)), 5);
    assert_eq!(g.keys[2] >> 32, 5);
    assert_eq!(g.keys[3] >> 32, u32::MAX as u64);
    assert_eq!(g.cell_end[0] - g.cell_start[0], 2);
    assert_eq!((g.cell_start[5], g.cell_end[5]), (2, 3));
    for c in 0..g.cell_start.len() {
        if c != 0 && c != 5 {
            assert_eq!(g.cell_start[c], g.cell_end[c], "cell {c}");
        }
    }
}

#[test]
fn rebuilding_reuses_the_grid() {
    let mut w = world(4, [1, 1]);
    let mut g = Grid::default();
    build_grid(&w, &mut g);
    let (kp, cap) = (g.keys.as_ptr(), g.keys.capacity());
    w.horde.set_pos(0, at(500, 500));
    build_grid(&w, &mut g);
    assert_eq!((g.keys.as_ptr(), g.keys.capacity()), (kp, cap));
    let c = cell_of(&w.params, w.horde.pos(0)) as usize;
    assert!(g.cell_end[c] > g.cell_start[c]);
}

#[test]
fn cells_clamp_to_the_grid() {
    let w = world(1, [2, 1]);
    let last = WorldPos {
        chunk: [1, 0],
        local: [Fx((1 << 26) - 1), Fx((1 << 26) - 1)],
    };
    assert_eq!(cell_of(&w.params, last), 511 * 1024 + 1023);
}
