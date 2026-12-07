//! Popfall: an endless bubble-shooter puzzle. Balls hang from a ceiling; aim the launcher, bank shots off the
//! walls, and join three or more of one colour to pop them. Anything left hanging from nothing falls.

mod grid;
mod look;
mod shot;

pub use grid::{COLS, Grid, LevelParams, MAX_COLORS, ROWS, generate, neighbors, width};
pub use look::PALETTE;
pub use shot::{
    AIM_MAX, AIM_MIN, AIM_UP, LAUNCHER, RADIUS, ROW_HEIGHT, Shot, WIDTH, ceiling, cell_center, cos,
    direction, sin,
};

use linterna::game::serde_fx;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PopfallConfig {
    /// Shot speed in units per tick, as raw Q16.16 (`65536` is one unit).
    #[serde(with = "serde_fx")]
    #[schemars(with = "i32")]
    pub shot_speed: Fx,
    /// How fast the launcher turns, in tenths of a degree per tick.
    pub aim_speed: i32,
    /// A fixed first board as text rows (`.` empty, `1` to `7` a colour); empty generates every level.
    pub layout: Vec<String>,
}

impl Default for PopfallConfig {
    fn default() -> Self {
        PopfallConfig {
            shot_speed: Fx(Fx::ONE.raw() / 2),
            aim_speed: 15,
            layout: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PopfallState {
    pub config: PopfallConfig,
    pub seed: u32,
    pub level: u32,
    pub grid: Grid,
    /// The launcher's angle in tenths of a degree (`AIM_UP` is straight up).
    pub aim: i32,
    /// The colour loaded in the launcher and the one after it.
    pub current: u8,
    pub next: u8,
    pub shot: Option<Shot>,
    /// Colours drawn so far this run; the counter for the colour draws.
    pub draws: u32,
    /// Shots landed since the ceiling last dropped, and drops this level.
    pub since_press: u32,
    pub presses: u32,
    pub score: u32,
    pub over: bool,
    /// Last tick's buttons, so Action fires once per press.
    pub held: u16,
}

pub struct Popfall;

/// Points for each popped ball and for each ball that falls.
pub const POP_POINTS: u32 = 10;
pub const DROP_POINTS: u32 = 20;
/// Points per level number for clearing a board.
pub const CLEAR_POINTS: u32 = 100;
/// A ball this many rows below the starting ceiling has crossed the danger line, and the run is over.
pub const DANGER_ROW: u32 = 13;

/// The board for `level`: the configured layout for level 1 when there is one, otherwise generated.
fn board(config: &PopfallConfig, seed: u32, level: u32) -> Grid {
    match Grid::from_rows(&config.layout) {
        Some(grid) if level == 1 && grid.count() > 0 => grid,
        _ => generate(seed, level),
    }
}

/// The next launcher colour: one still on the board, drawn by a counter so the sequence depends only on
/// the seed and how many colours came before.
fn pick(seed: u32, draws: &mut u32, grid: &Grid) -> u8 {
    let r = TickCtx::new(seed, 0).rand(2, *draws);
    *draws += 1;
    let colors = grid.colors();
    match colors.len() {
        0 => 1 + (r % 3) as u8,
        n => colors[r as usize % n],
    }
}

impl Popfall {
    fn fresh(config: &PopfallConfig, seed: u32) -> PopfallState {
        let grid = board(config, seed, 1);
        let mut draws = 0;
        let current = pick(seed, &mut draws, &grid);
        let next = pick(seed, &mut draws, &grid);
        PopfallState {
            config: config.clone(),
            seed,
            level: 1,
            grid,
            aim: AIM_UP,
            current,
            next,
            shot: None,
            draws,
            since_press: 0,
            presses: 0,
            score: 0,
            over: false,
            held: 0,
        }
    }

    fn fire(state: &mut PopfallState) {
        state.shot = Some(Shot {
            pos: LAUNCHER,
            vel: direction(state.aim) * state.config.shot_speed,
            color: state.current,
        });
        state.current = state.next;
        state.next = pick(state.seed, &mut state.draws, &state.grid);
    }

    /// Reloads any launcher colour that is no longer on the board.
    fn refill(state: &mut PopfallState) {
        let colors = state.grid.colors();
        if colors.is_empty() {
            return;
        }
        if !colors.contains(&state.current) {
            state.current = pick(state.seed, &mut state.draws, &state.grid);
        }
        if !colors.contains(&state.next) {
            state.next = pick(state.seed, &mut state.draws, &state.grid);
        }
    }

    fn land(state: &mut PopfallState, ctx: &mut TickCtx) {
        let Some(shot) = state.shot.take() else {
            return;
        };
        let Some((row, col)) = shot.snap(&state.grid, state.presses) else {
            Popfall::end(state, ctx);
            return;
        };
        state.grid.set(row, col, shot.color);
        let (popped, fell) = state.grid.settle(row, col);
        state.score += popped * POP_POINTS + fell * DROP_POINTS;
        if popped > 0 {
            ctx.emit("pop", popped, fell as i32);
        }
        Popfall::refill(state);
        if state.grid.count() == 0 {
            Popfall::advance(state, ctx);
            return;
        }
        state.since_press += 1;
        if state.since_press >= LevelParams::for_level(state.level).press_every {
            state.since_press = 0;
            state.presses += 1;
            ctx.emit("press", state.presses, 0);
        }
        let lowest = state.grid.lowest_row().map_or(0, |r| r as u32);
        if lowest + state.presses >= DANGER_ROW {
            Popfall::end(state, ctx);
        }
    }

    /// The board is clear: score it and hang the next level's board from a fresh ceiling.
    fn advance(state: &mut PopfallState, ctx: &mut TickCtx) {
        state.score += state.level * CLEAR_POINTS;
        state.level += 1;
        state.grid = board(&state.config, state.seed, state.level);
        state.presses = 0;
        state.since_press = 0;
        state.current = pick(state.seed, &mut state.draws, &state.grid);
        state.next = pick(state.seed, &mut state.draws, &state.grid);
        ctx.emit("level", state.level, 0);
    }

    fn end(state: &mut PopfallState, ctx: &mut TickCtx) {
        state.over = true;
        ctx.emit("over", state.level, state.score as i32);
    }
}

impl Game for Popfall {
    type Config = PopfallConfig;
    type State = PopfallState;
    const NAME: &'static str = "popfall";
    const TICK_RATE: u32 = 60;

    fn init(config: &PopfallConfig, seed: u32) -> Result<PopfallState, ConfigError> {
        let bad = |field: &str, problem: &str| ConfigError::Invalid {
            field: field.into(),
            problem: problem.into(),
        };
        if config.shot_speed <= Fx::ZERO || config.shot_speed > Fx::from_int(2) {
            return Err(bad(
                "shot_speed",
                "must be above 0 and at most 2 units per tick",
            ));
        }
        if !(1..=200).contains(&config.aim_speed) {
            return Err(bad(
                "aim_speed",
                "must be 1 to 200 tenths of a degree per tick",
            ));
        }
        if !config.layout.is_empty() {
            let problem =
                "rows of `.` and `1` to `7`, at most 14 rows, with balls hanging from the first";
            let hangs = |mut grid: Grid| grid.count() > 0 && grid.drop_floating() == 0;
            if !Grid::from_rows(&config.layout).is_some_and(hangs) {
                return Err(bad("layout", problem));
            }
        }
        Ok(Popfall::fresh(config, seed))
    }

    fn tick(state: &mut PopfallState, inputs: &Inputs, ctx: &mut TickCtx) {
        let input = inputs.players[0];
        let pressed = input.buttons & buttons::ACTION != 0 && state.held & buttons::ACTION == 0;
        state.held = input.buttons;
        if state.over {
            if pressed {
                *state = Popfall::fresh(&state.config, state.seed);
            }
            return;
        }
        let turn = i32::from(input.axis[0]) * state.config.aim_speed;
        state.aim = (state.aim - turn).clamp(AIM_MIN, AIM_MAX);
        if let Some(shot) = state.shot.as_mut() {
            if shot.fly(&state.grid, state.presses) {
                Popfall::land(state, ctx);
            }
        } else if pressed {
            Popfall::fire(state);
        }
    }

    fn hash(state: &PopfallState, h: &mut StateHasher) {
        h.write_u32(state.seed);
        h.write_u32(state.level);
        for &cell in &state.grid.cells {
            h.write_u32(u32::from(cell));
        }
        h.write_i32(state.aim);
        h.write_u32(u32::from(state.current));
        h.write_u32(u32::from(state.next));
        h.write_u32(u32::from(state.shot.is_some()));
        if let Some(shot) = &state.shot {
            h.write_fx(shot.pos.x);
            h.write_fx(shot.pos.y);
            h.write_fx(shot.vel.x);
            h.write_fx(shot.vel.y);
            h.write_u32(u32::from(shot.color));
        }
        for v in [state.draws, state.since_press, state.presses, state.score] {
            h.write_u32(v);
        }
        h.write_u32(u32::from(state.over));
        h.write_u32(u32::from(state.held));
    }

    fn draw(state: &PopfallState, out: &mut DrawList) {
        look::draw(state, out);
    }

    fn background(_state: &PopfallState) -> Option<Color> {
        Some(Color::Dim)
    }

    fn view(_state: &PopfallState) -> View {
        View {
            center: WorldPos::from_units(Fx(WIDTH.raw() / 2), Fx::from_int(-7)),
            half_height: Fx::from_int(8),
        }
    }
}
