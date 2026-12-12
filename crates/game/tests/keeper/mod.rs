//! Saveable test games: `Keeper` is at state version 2, `KeeperV1` is the same game before its state renamed
//! `count` to `coins`, and `Leaky` hashes a field its saves drop.
#![allow(dead_code)]

use fixed::{Fx, Vec2Fx, WorldPos};
use game::save::{Migrating, SaveGame};
use game::{ConfigError, DrawList, Game, Inputs, PlayerInput, StateHasher, TickCtx, View, buttons};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct KeeperConfig {
    pub step: i32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct KeeperState {
    #[serde(with = "game::serde_pos")]
    pub pos: WorldPos,
    pub coins: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct KeeperStateV1 {
    #[serde(with = "game::serde_pos")]
    pub pos: WorldPos,
    pub count: u32,
}

pub fn input_at(t: u32) -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput {
        axis: [(t % 3) as i8 - 1, (t % 4) as i8 - 2],
        buttons: if t.is_multiple_of(5) {
            buttons::ACTION
        } else {
            0
        },
    };
    i
}

fn start(config: &KeeperConfig) -> Result<WorldPos, ConfigError> {
    if config.step <= 0 {
        return Err(ConfigError::Invalid {
            field: "step".into(),
            problem: "must be positive".into(),
        });
    }
    Ok(WorldPos::default())
}

fn advance(pos: &mut WorldPos, coins: &mut u32, step: i32, inputs: &Inputs, ctx: &mut TickCtx) {
    let p = inputs.players[0];
    let d = Vec2Fx::new(
        Fx::from_int(p.axis[0] as i32 * step),
        Fx::from_int(p.axis[1] as i32 * step),
    );
    *pos = pos.offset(d);
    if p.buttons & buttons::ACTION != 0 || ctx.rand(3, 0).is_multiple_of(4) {
        *coins += 1 + ctx.rand(4, 0) % 7;
        ctx.emit("coin", 0, *coins as i32);
    }
}

fn view() -> View {
    View {
        center: WorldPos::default(),
        half_height: Fx::from_int(9),
    }
}

pub struct Keeper;

impl Game for Keeper {
    type Config = KeeperConfig;
    type State = KeeperState;
    const NAME: &'static str = "keeper";
    const TICK_RATE: u32 = 60;

    fn init(config: &KeeperConfig, _seed: u32) -> Result<KeeperState, ConfigError> {
        Ok(KeeperState {
            pos: start(config)?,
            coins: 0,
        })
    }

    fn tick(state: &mut KeeperState, inputs: &Inputs, ctx: &mut TickCtx) {
        advance(&mut state.pos, &mut state.coins, 1, inputs, ctx);
    }

    fn hash(state: &KeeperState, h: &mut StateHasher) {
        h.write_pos(state.pos);
        h.write_u32(state.coins);
    }

    fn draw(_state: &KeeperState, _out: &mut DrawList) {}

    fn view(_state: &KeeperState) -> View {
        view()
    }
}

impl SaveGame for Keeper {
    const STATE_VERSION: u32 = 2;
    const GAME_VERSION: &'static str = "2.0.0";
    const SLOTS: &'static [&'static str] = &["quick", "slot-1"];

    fn migrate(from: u32, save: &mut Migrating) -> Result<(), String> {
        match from {
            1 => {
                let state = save
                    .state
                    .as_object_mut()
                    .ok_or("the state is not an object")?;
                let count = state.remove("count").ok_or("no count")?;
                state.insert("coins".into(), count);
                Ok(())
            }
            _ => Err(format!("unknown state version {from}")),
        }
    }

    fn label(state: &KeeperState) -> String {
        format!("{} coins", state.coins)
    }
}

pub struct KeeperV1;

impl Game for KeeperV1 {
    type Config = KeeperConfig;
    type State = KeeperStateV1;
    const NAME: &'static str = "keeper";
    const TICK_RATE: u32 = 60;

    fn init(config: &KeeperConfig, _seed: u32) -> Result<KeeperStateV1, ConfigError> {
        Ok(KeeperStateV1 {
            pos: start(config)?,
            count: 0,
        })
    }

    fn tick(state: &mut KeeperStateV1, inputs: &Inputs, ctx: &mut TickCtx) {
        advance(&mut state.pos, &mut state.count, 1, inputs, ctx);
    }

    fn hash(state: &KeeperStateV1, h: &mut StateHasher) {
        h.write_pos(state.pos);
        h.write_u32(state.count);
    }

    fn draw(_state: &KeeperStateV1, _out: &mut DrawList) {}

    fn view(_state: &KeeperStateV1) -> View {
        view()
    }
}

impl SaveGame for KeeperV1 {}

#[derive(Clone, Serialize, Deserialize)]
pub struct LeakyState {
    pub kept: u32,
    #[serde(skip)]
    pub dropped: u32,
}

pub struct Leaky;

impl Game for Leaky {
    type Config = KeeperConfig;
    type State = LeakyState;
    const NAME: &'static str = "leaky";
    const TICK_RATE: u32 = 60;

    fn init(_config: &KeeperConfig, _seed: u32) -> Result<LeakyState, ConfigError> {
        Ok(LeakyState {
            kept: 0,
            dropped: 0,
        })
    }

    fn tick(state: &mut LeakyState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        state.kept += 1;
        state.dropped += 2;
    }

    fn hash(state: &LeakyState, h: &mut StateHasher) {
        h.write_u32(state.kept);
        h.write_u32(state.dropped);
    }

    fn draw(_state: &LeakyState, _out: &mut DrawList) {}

    fn view(_state: &LeakyState) -> View {
        view()
    }
}

impl SaveGame for Leaky {}

/// `Keeper` in a later release: a new hashed field that old saves fill with its default, at the same state version.
#[derive(Clone, Serialize, Deserialize)]
pub struct KeeperNextState {
    #[serde(with = "game::serde_pos")]
    pub pos: WorldPos,
    pub coins: u32,
    #[serde(default)]
    pub bonus: u32,
}

pub struct KeeperNext;

impl Game for KeeperNext {
    type Config = KeeperConfig;
    type State = KeeperNextState;
    const NAME: &'static str = "keeper";
    const TICK_RATE: u32 = 60;

    fn init(config: &KeeperConfig, _seed: u32) -> Result<KeeperNextState, ConfigError> {
        Ok(KeeperNextState {
            pos: start(config)?,
            coins: 0,
            bonus: 0,
        })
    }

    fn tick(state: &mut KeeperNextState, inputs: &Inputs, ctx: &mut TickCtx) {
        advance(&mut state.pos, &mut state.coins, 1, inputs, ctx);
        state.bonus += state.coins / 1_000_000;
    }

    fn hash(state: &KeeperNextState, h: &mut StateHasher) {
        h.write_pos(state.pos);
        h.write_u32(state.coins);
        h.write_u32(state.bonus);
    }

    fn draw(_state: &KeeperNextState, _out: &mut DrawList) {}

    fn view(_state: &KeeperNextState) -> View {
        view()
    }
}

impl SaveGame for KeeperNext {
    const STATE_VERSION: u32 = 2;
    const GAME_VERSION: &'static str = "2.1.0";
}
