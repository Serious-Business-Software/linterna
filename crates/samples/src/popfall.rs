//! Popfall: an endless bubble-shooter puzzle. Balls hang from a ceiling; aim the launcher, bank shots off the
//! walls, and join three or more of one colour to pop them. Anything left hanging from nothing falls.

mod grid;
mod shot;

pub use grid::{COLS, Grid, LevelParams, MAX_COLORS, ROWS, generate, neighbors, width};
pub use shot::{
    AIM_MAX, AIM_MIN, AIM_UP, LAUNCHER, RADIUS, ROW_HEIGHT, Shot, WIDTH, ceiling, cell_center, cos,
    direction, sin,
};
