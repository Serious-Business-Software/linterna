//! Popfall's shot flight on its own: integer trigonometry, wall bounces, stopping at the ceiling or a ball
//! without passing through it, and snapping to the nearest free cell.

use linterna::prelude::*;
use samples::popfall::{
    AIM_MAX, AIM_MIN, Grid, LAUNCHER, RADIUS, Shot, WIDTH, ceiling, cell_center, cos, direction,
    sin,
};

fn shot(pos: Vec2Fx, vel: Vec2Fx) -> Shot {
    Shot { pos, vel, color: 1 }
}

/// Flies until the shot stops; returns the ticks taken. Panics if it never stops.
fn fly(shot: &mut Shot, grid: &Grid) -> u32 {
    for t in 1..1000 {
        assert!(
            shot.pos.x >= RADIUS && shot.pos.x <= WIDTH - RADIUS,
            "{shot:?}"
        );
        if shot.fly(grid, 0) {
            return t;
        }
    }
    panic!("the shot never stopped: {shot:?}");
}

#[test]
fn the_trigonometry_is_exact_at_the_axes_and_close_between() {
    assert_eq!(sin(0), Fx::ZERO);
    assert_eq!(sin(900), Fx::ONE);
    assert_eq!(cos(900), Fx::ZERO);
    assert_eq!(sin(-300), -sin(300));
    let half = Fx::parse("0.5").unwrap();
    assert!((sin(300) - half).raw().abs() < 200, "{:?}", sin(300));
    assert!((cos(600) - half).raw().abs() < 200, "{:?}", cos(600));
    for aim in (AIM_MIN..=AIM_MAX).step_by(50) {
        let len = direction(aim).length_raw() as i32;
        assert!((len - Fx::ONE.raw()).abs() < 200, "aim {aim}: {len}");
    }
}

#[test]
fn a_straight_shot_stops_under_the_ceiling_and_snaps_to_the_first_nearest_cell() {
    let grid = Grid::empty();
    let mut s = shot(LAUNCHER, direction(900) * Fx::parse("0.5").unwrap());
    fly(&mut s, &grid);
    assert_eq!(s.pos.x, LAUNCHER.x);
    assert!(s.pos.y + RADIUS >= ceiling(0));
    // x = 4 is as near cell 3 (x = 3.5) as cell 4 (x = 4.5); the tie goes to the first.
    assert_eq!(s.snap(&grid, 0), Some((0, 3)));
}

#[test]
fn a_shot_bounces_off_a_side_wall_and_keeps_its_speed() {
    let grid = Grid::empty();
    let speed = Fx::parse("0.5").unwrap();
    let mut s = shot(LAUNCHER, direction(1500) * speed);
    let start = s.vel;
    for _ in 0..30 {
        if s.vel.x > Fx::ZERO {
            break;
        }
        s.fly(&grid, 0);
    }
    assert_eq!(s.vel.x, -start.x);
    assert_eq!(s.vel.y, start.y);
    assert!(s.pos.x >= RADIUS);
}

#[test]
fn a_fast_shot_cannot_pass_through_a_ball() {
    let mut grid = Grid::empty();
    grid.set(8, 3, 2);
    let ball = cell_center(8, 3, 0);
    let mut s = shot(
        Vec2Fx::new(ball.x, LAUNCHER.y),
        direction(900) * Fx::from_int(2),
    );
    fly(&mut s, &grid);
    assert!(s.pos.y < ball.y, "{s:?}");
    // Under the ball at x = 3.5, the odd row's cells at x = 3 and x = 4 tie; the first wins.
    assert_eq!(s.snap(&grid, 0), Some((9, 2)));
}

#[test]
fn a_shot_beside_a_ball_snaps_next_to_it() {
    let mut grid = Grid::empty();
    grid.set(0, 0, 1);
    let mut s = shot(
        Vec2Fx::new(RADIUS, LAUNCHER.y),
        direction(900) * Fx::parse("0.5").unwrap(),
    );
    fly(&mut s, &grid);
    let cell = s.snap(&grid, 0).unwrap();
    assert_eq!(cell, (1, 0));
}

#[test]
fn a_lowered_ceiling_moves_every_cell_down_one_row() {
    let drop = cell_center(0, 0, 0).y - cell_center(0, 0, 1).y;
    assert_eq!(drop, cell_center(0, 0, 0).y - cell_center(1, 0, 0).y);
    assert_eq!(cell_center(1, 0, 0).x - cell_center(0, 0, 0).x, RADIUS);
}
