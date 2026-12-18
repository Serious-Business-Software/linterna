#![forbid(unsafe_code)]
//! Lantern on the game API: a dark maze, a lantern that lights a few cells, slow wanderers drawn by noise, and an
//! exit to reach. Deterministic, integer only, with a simple bot.

pub mod bot;
pub mod draw;
#[cfg(feature = "goals")]
pub mod goal_bot;
pub mod maze;
pub mod rules;
pub mod sprites;

use fixed::{Fx, WorldPos};
use game::{Color, ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use rules::{Mover, Params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use rules::{LanternState, Phase, Wanderer};

/// Sizes are in cells, times in ticks, radii in cells of maze distance.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct LanternConfig {
    pub width: u32,
    pub height: u32,
    /// Extra walls removed after the perfect maze is carved, so there are alternative routes.
    pub loops: u32,
    pub walk_ticks: u32,
    /// Ticks per move while running (holding the action button), which makes a noise each step.
    pub run_ticks: u32,
    pub light: u32,
    pub wanderers: u32,
    /// Wanderers start at least this many cells of maze distance from the player. Written only when not the
    /// default, so configs, replays and saves recorded before it existed keep their exact bytes.
    #[serde(skip_serializing_if = "default_gap")]
    pub start_gap: u32,
    pub wander_ticks: u32,
    pub noise: u32,
    /// The player is a simple bot that walks the shortest path to the exit.
    pub bot: bool,
    /// Draw with the packed sprites (`assets.json`); false draws plain shapes. Only drawing reads it: it is not
    /// hashed and never changes the simulation.
    pub art: bool,
}

impl Default for LanternConfig {
    fn default() -> LanternConfig {
        LanternConfig {
            width: 15,
            height: 11,
            loops: 6,
            walk_ticks: 8,
            run_ticks: 4,
            light: 3,
            wanderers: 4,
            start_gap: rules::START_GAP,
            wander_ticks: 14,
            noise: 6,
            bot: false,
            art: true,
        }
    }
}

fn default_gap(gap: &u32) -> bool {
    *gap == rules::START_GAP
}

fn invalid(field: &str, problem: impl ToString) -> ConfigError {
    ConfigError::Invalid {
        field: field.into(),
        problem: problem.to_string(),
    }
}

/// The largest maze side, in cells.
const MAX_SIDE: u32 = 64;

pub struct Lantern;

impl Game for Lantern {
    type Config = LanternConfig;
    type State = LanternState;
    const NAME: &'static str = "lantern";
    const TICK_RATE: u32 = rules::TICK_RATE;

    fn init(c: &LanternConfig, seed: u32) -> Result<LanternState, ConfigError> {
        for (field, v) in [("width", c.width), ("height", c.height)] {
            if !(2..=MAX_SIDE).contains(&v) {
                return Err(invalid(field, "must be from 2 to 64"));
            }
        }
        for (field, v) in [
            ("walk_ticks", c.walk_ticks),
            ("run_ticks", c.run_ticks),
            ("wander_ticks", c.wander_ticks),
            // A gap of 0 could put a wanderer on the player's start cell.
            ("start_gap", c.start_gap),
        ] {
            if v == 0 {
                return Err(invalid(field, "must be at least 1"));
            }
        }
        let cells = c.width * c.height;
        let walls = 2 * cells - c.width - c.height - (cells - 1);
        if c.loops > walls {
            return Err(invalid("loops", format!("must be at most {walls}")));
        }
        let state = LanternState::new(
            Params {
                width: c.width,
                height: c.height,
                loops: c.loops,
                walk_ticks: c.walk_ticks,
                run_ticks: c.run_ticks,
                light: c.light,
                wanderers: c.wanderers,
                start_gap: c.start_gap,
                wander_ticks: c.wander_ticks,
                noise: c.noise,
                bot: c.bot,
                art: c.art,
            },
            seed,
        );
        if state.wanderers.len() < c.wanderers as usize {
            let problem = format!(
                "only {} cells are at least {} from the start, and not on the exit",
                state.wanderers.len(),
                c.start_gap
            );
            return Err(invalid("wanderers", problem));
        }
        Ok(state)
    }

    fn tick(state: &mut LanternState, inputs: &Inputs, ctx: &mut TickCtx) {
        rules::step(state, inputs, ctx);
    }

    fn hash(s: &LanternState, h: &mut StateHasher) {
        // `start_gap` is left out: it acts only at `init`, and the wanderers' starting cells it chose are hashed.
        let p = &s.params;
        for v in [
            p.width,
            p.height,
            p.loops,
            p.walk_ticks,
            p.run_ticks,
            p.light,
            p.wanderers,
            p.wander_ticks,
            p.noise,
            u32::from(p.bot),
            s.seed,
        ] {
            h.write_u32(v);
        }
        for o in &s.maze.open {
            h.write_u32(u32::from(*o));
        }
        h.write_u32(s.exit as u32);
        let cell = |c: Option<usize>| c.map_or(u32::MAX, |c| c as u32);
        let mover = |h: &mut StateHasher, m: &Mover| {
            for v in [m.at as u32, cell(m.next), m.left, m.dur] {
                h.write_u32(v);
            }
        };
        mover(h, &s.player);
        h.write_u32(s.wanderers.len() as u32);
        for w in &s.wanderers {
            mover(h, &w.mover);
            h.write_u32(cell(w.came_from));
            h.write_u32(cell(w.target));
        }
        for b in &s.seen {
            h.write_u32(u32::from(*b));
        }
        let (phase, by) = match s.phase {
            Phase::Playing => (1, 0),
            Phase::Escaped => (2, 0),
            Phase::Caught { by } => (3, by),
        };
        for v in [phase, by, s.ticks] {
            h.write_u32(v);
        }
        let (ring_cell, ring_age) = s.ring.map_or((u32::MAX, 0), |(c, a)| (c as u32, a));
        h.write_u32(ring_cell);
        h.write_u32(ring_age);
    }

    fn draw(s: &LanternState, out: &mut DrawList) {
        draw::draw(s, out);
    }

    fn reserves_start(state: &LanternState) -> bool {
        state.phase != Phase::Playing
    }

    /// The unexplored void is the darkest thing on screen.
    fn background(_s: &LanternState) -> Option<Color> {
        Some(Color::Black)
    }

    fn view(s: &LanternState) -> View {
        View {
            center: WorldPos {
                chunk: [0, 0],
                local: [Fx::from_int(512), Fx::from_int(512)],
            },
            half_height: Fx(((s.params.height as i32 + 1) << 16)
                .max(((s.params.width as i32 + 1) << 16) / 16 * 9)),
        }
    }
}
