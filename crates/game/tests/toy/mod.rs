//! A counter game used by the game crate's tests.
#![allow(dead_code)]

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx, View, buttons,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ToyConfig {
    pub start: i32,
}

#[derive(Clone, Serialize)]
pub struct ToyState {
    #[serde(with = "game::serde_pos")]
    pub pos: WorldPos,
    pub counter: u32,
}

pub struct Toy;

impl Game for Toy {
    type Config = ToyConfig;
    type State = ToyState;
    const NAME: &'static str = "toy";
    const TICK_RATE: u32 = 60;

    fn init(config: &ToyConfig, _seed: u32) -> Result<ToyState, ConfigError> {
        if config.start < 0 {
            return Err(ConfigError::Invalid {
                field: "start".into(),
                problem: "must not be negative".into(),
            });
        }
        Ok(ToyState {
            pos: WorldPos::from_units(Fx::from_int(config.start), Fx::ZERO),
            counter: 0,
        })
    }

    fn tick(state: &mut ToyState, inputs: &Inputs, ctx: &mut TickCtx) {
        let p = inputs.players[0];
        let d = Vec2Fx::new(
            Fx::from_int(p.axis[0] as i32),
            Fx::from_int(p.axis[1] as i32),
        );
        state.pos = state.pos.offset(d);
        if p.buttons & buttons::ACTION != 0 {
            state.counter += 1;
            ctx.emit("press", 1, ctx.tick() as i32);
        }
        if ctx.rand(1, 0) & 1 == 1 {
            state.counter += 1000;
        }
    }

    fn hash(state: &ToyState, h: &mut StateHasher) {
        h.write_pos(state.pos);
        h.write_u32(state.counter);
    }

    fn draw(state: &ToyState, out: &mut DrawList) {
        out.push(
            0,
            false,
            DrawItem::Circle {
                center: state.pos,
                radius: Fx::ONE,
                color: Color::White,
            },
        );
    }

    fn view(state: &ToyState) -> View {
        View {
            center: state.pos,
            half_height: Fx::from_int(9),
        }
    }
}
