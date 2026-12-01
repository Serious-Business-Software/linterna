use lantern::maze::{FAR, Maze, SIDES};

fn open_sides(m: &Maze) -> usize {
    m.open
        .iter()
        .map(|o| o.count_ones() as usize)
        .sum::<usize>()
        / 2
}

#[test]
fn the_same_seed_gives_the_same_maze_and_other_seeds_differ() {
    assert_eq!(Maze::generate(15, 11, 6, 1), Maze::generate(15, 11, 6, 1));
    assert_ne!(Maze::generate(15, 11, 6, 1), Maze::generate(15, 11, 6, 2));
}

#[test]
fn every_cell_is_reachable_from_the_start() {
    for seed in 0..60 {
        for (w, h) in [(15, 11), (2, 2), (9, 4), (30, 20)] {
            let m = Maze::generate(w, h, 0, seed);
            let d = m.distances(&[0]);
            assert!(d.iter().all(|&x| x != FAR), "seed {seed}, {w}x{h}");
        }
    }
}

#[test]
fn the_maze_is_perfect_before_loops_and_each_loop_opens_one_wall() {
    for seed in 0..30 {
        let m = Maze::generate(15, 11, 0, seed);
        assert_eq!(open_sides(&m), m.cells() - 1, "seed {seed}");
        let m = Maze::generate(15, 11, 6, seed);
        assert_eq!(open_sides(&m), m.cells() - 1 + 6, "seed {seed}");
    }
}

#[test]
fn open_sides_match_from_both_cells_and_never_lead_outside() {
    let m = Maze::generate(15, 11, 6, 3);
    for c in 0..m.cells() {
        for s in SIDES {
            if m.open[c] & s != 0 {
                let n = m.neighbour(c, s).expect("an open side leads to a cell");
                assert!(m.exits(n).any(|x| x == c));
            }
        }
    }
}
