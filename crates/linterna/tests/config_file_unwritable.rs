//! A shipped desktop game names a config file in its author's source folder, which no player has. It must start on the
//! config it was built with, not stop because it cannot write there.

use linterna::prelude::*;

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct SpeedConfig {
    speed: i32,
}

#[derive(Clone, serde::Serialize)]
struct Speed {
    speed: i32,
}

struct SpeedGame;

impl Game for SpeedGame {
    type Config = SpeedConfig;
    type State = Speed;
    const NAME: &'static str = "speed";
    const TICK_RATE: u32 = 60;

    fn init(config: &SpeedConfig, _seed: u32) -> Result<Speed, ConfigError> {
        Ok(Speed {
            speed: config.speed,
        })
    }

    fn tick(_state: &mut Speed, _inputs: &Inputs, _ctx: &mut TickCtx) {}

    fn hash(state: &Speed, h: &mut StateHasher) {
        h.write_i32(state.speed);
    }

    fn draw(_state: &Speed, _out: &mut DrawList) {}

    fn view(_state: &Speed) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }
}

#[test]
fn a_game_starts_on_its_own_config_where_the_file_cannot_be_written() {
    let gone = std::env::temp_dir()
        .join(format!("linterna-no-such-folder-{}", std::process::id()))
        .join("speed.json");
    let play = linterna::play::<SpeedGame>(SpeedConfig { speed: 7 }).config_file(&gone);
    assert_eq!(play.session().unwrap().state().speed, 7);
    assert!(!gone.exists());
}
