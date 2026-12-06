//! Popfall's grid: hex neighbours, text layouts, falling clusters, and deterministic level generation whose
//! difficulty only rises.

use samples::popfall::{COLS, Grid, LevelParams, MAX_COLORS, ROWS, generate, neighbors, width};

#[test]
fn odd_rows_are_shifted_and_one_shorter() {
    assert_eq!(width(0), COLS);
    assert_eq!(width(1), COLS - 1);
    let mut even = neighbors(2, 3);
    even.sort();
    assert_eq!(even, vec![(1, 2), (1, 3), (2, 2), (2, 4), (3, 2), (3, 3)]);
    let mut odd = neighbors(1, 3);
    odd.sort();
    assert_eq!(odd, vec![(0, 3), (0, 4), (1, 2), (1, 4), (2, 3), (2, 4)]);
    let mut corner = neighbors(0, 0);
    corner.sort();
    assert_eq!(corner, vec![(0, 1), (1, 0)]);
}

#[test]
fn a_layout_parses_and_bad_layouts_are_refused() {
    let grid = Grid::from_rows(&["12......", "3......"]).unwrap();
    assert_eq!(grid.get(0, 0), 1);
    assert_eq!(grid.get(0, 1), 2);
    assert_eq!(grid.get(1, 0), 3);
    assert_eq!(grid.count(), 3);
    assert_eq!(grid.colors(), vec![1, 2, 3]);
    assert_eq!(grid.lowest_row(), Some(1));
    assert!(Grid::from_rows(&["x"]).is_none());
    assert!(Grid::from_rows(&["........", ".......1"]).is_none());
    assert!(Grid::from_rows(&vec!["."; ROWS + 1]).is_none());
}

#[test]
fn balls_cut_off_from_the_ceiling_fall() {
    let mut grid = Grid::from_rows(&["1.......", "1......", "", "1......."]).unwrap();
    assert_eq!(grid.drop_floating(), 1);
    assert_eq!(grid.count(), 2);
    assert_eq!(grid.get(3, 0), 0);
}

#[test]
fn generation_depends_only_on_the_seed_and_level() {
    assert_eq!(generate(7, 1), generate(7, 1));
    assert_eq!(generate(7, 9), generate(7, 9));
    assert_ne!(generate(7, 1), generate(8, 1));
    assert_ne!(generate(7, 1), generate(7, 2));
}

#[test]
fn difficulty_never_falls_as_levels_rise() {
    let first = LevelParams::for_level(1);
    assert_eq!(first.colors, 3);
    for level in 1..100 {
        let (a, b) = (
            LevelParams::for_level(level),
            LevelParams::for_level(level + 1),
        );
        assert!(b.colors >= a.colors, "colours at {level}");
        assert!(b.rows >= a.rows, "rows at {level}");
        assert!(b.press_every <= a.press_every, "press interval at {level}");
    }
    let late = LevelParams::for_level(100);
    assert!(late.colors >= 6 && late.colors <= MAX_COLORS);
    assert!(late.rows > first.rows);
    assert!(late.press_every < first.press_every);
    assert!(late.press_every >= 1);
}

#[test]
fn generated_boards_hang_from_the_ceiling_in_the_level_colours() {
    for seed in 1..6 {
        for level in 1..30 {
            let params = LevelParams::for_level(level);
            let mut grid = generate(seed, level);
            assert!(grid.count() > 0);
            assert!(grid.colors().iter().all(|&c| c >= 1 && c <= params.colors));
            assert!(grid.lowest_row().unwrap() < params.rows.min(ROWS));
            assert_eq!(grid.drop_floating(), 0, "seed {seed} level {level}");
        }
    }
}

#[test]
fn later_levels_open_gaps_for_bank_shots() {
    let gappy = (1..40).any(|seed| {
        let params = LevelParams::for_level(6);
        let grid = generate(seed, 6);
        let full: usize = (0..params.rows).map(width).sum();
        (grid.count() as usize) < full
    });
    assert!(gappy);
}
