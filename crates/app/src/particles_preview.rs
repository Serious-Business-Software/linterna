//! A small particle fountain preview for `game-capture` and agent sessions with previews enabled.

use fixed::{Fx, WorldPos};
use game::{
    Color, ConfigError, DrawList, Emitter, EmitterConfig, Game, Inputs, StateHasher, TickCtx, View,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How many fountains the preview shows.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ParticlesConfig {
    pub count: u32,
}

impl Default for ParticlesConfig {
    fn default() -> ParticlesConfig {
        ParticlesConfig { count: 3 }
    }
}

/// The preview state keeps the emitters out of JSON because they are rebuilt from the seed.
#[derive(Clone, Serialize)]
pub struct ParticlesState {
    seed: u32,
    tick: u32,
    #[serde(skip)]
    emitters: Vec<Emitter>,
}

pub struct Particles;

impl Game for Particles {
    type Config = ParticlesConfig;
    type State = ParticlesState;
    const NAME: &'static str = "particles";
    const TICK_RATE: u32 = 60;

    fn init(config: &ParticlesConfig, seed: u32) -> Result<ParticlesState, ConfigError> {
        if !(1..=6).contains(&config.count) {
            return Err(ConfigError::Invalid {
                field: "count".into(),
                problem: "must be from 1 through 6".into(),
            });
        }
        let indent = |text: &str| text.to_string();
        let base = |spawn_rate: &str, colors: Vec<Color>, direction: [&str; 2]| EmitterConfig {
            spawn_rate: indent(spawn_rate),
            lifetime: [30, 60],
            speed: [indent("1.2"), indent("3")],
            direction: direction.map(indent),
            spread: indent("0.8"),
            gravity: [indent("0"), indent("0.06")],
            drag: indent("0.99"),
            size: [indent("0.3"), indent("0.08")],
            colors,
            cap: 512,
            ..EmitterConfig::default()
        };
        let palettes = [
            vec![Color::White, Color::Yellow, Color::Orange, Color::Red],
            vec![Color::White, Color::Cyan, Color::Blue, Color::Purple],
            vec![Color::White, Color::Pink, Color::Purple, Color::Blue],
        ];
        let directions = [["0.35", "-1"], ["0", "-1"], ["-0.35", "-1"]];
        let mut emitters = Vec::with_capacity(config.count as usize);
        for i in 0..config.count as usize {
            let x = Fx::from_int((i as i32 - 1) * 5);
            let position = WorldPos::from_units(x, Fx::from_int(4));
            let palette = palettes[i % palettes.len()].clone();
            let direction = directions[i % directions.len()];
            emitters.push(Emitter::new(base("4", palette, direction), position)?);
        }
        Ok(ParticlesState {
            seed,
            tick: 0,
            emitters,
        })
    }

    fn tick(state: &mut ParticlesState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        for (i, emitter) in state.emitters.iter_mut().enumerate() {
            emitter.tick(state.seed, state.tick, i as u32);
        }
        state.tick += 1;
    }

    fn hash(state: &ParticlesState, h: &mut StateHasher) {
        h.write_u32(state.seed);
        h.write_u32(state.tick);
        h.write_u32(state.emitters.len() as u32);
        for emitter in &state.emitters {
            emitter.hash(h);
        }
    }

    fn draw(state: &ParticlesState, out: &mut DrawList) {
        for (i, emitter) in state.emitters.iter().enumerate() {
            emitter.draw(out, 1_000 + i as u32 * 1_000);
        }
    }

    fn view(_state: &ParticlesState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(8),
        }
    }

    fn background(_state: &ParticlesState) -> Option<Color> {
        Some(Color::Black)
    }
}
