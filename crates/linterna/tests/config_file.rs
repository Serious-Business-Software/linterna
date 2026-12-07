//! `play(config).config_file(path)` writes the config out when the file is missing and reads it back when it
//! exists, so a game's numbers can be tuned in a file while it runs (F-89).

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
fn a_missing_file_is_written_and_an_existing_one_wins() {
    let path =
        std::env::temp_dir().join(format!("linterna-config-file-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);

    let first = linterna::play::<SpeedGame>(SpeedConfig { speed: 3 })
        .config_file(&path)
        .session()
        .unwrap();
    assert_eq!(first.state().speed, 3);
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains("\"speed\": 3"), "{written}");

    std::fs::write(&path, "{ \"speed\": 8 }").unwrap();
    let second = linterna::play::<SpeedGame>(SpeedConfig { speed: 3 })
        .config_file(&path)
        .session()
        .unwrap();
    assert_eq!(second.state().speed, 8);

    std::fs::write(&path, "{ \"speed\": \"fast\" }").unwrap();
    let broken = linterna::play::<SpeedGame>(SpeedConfig { speed: 3 })
        .config_file(&path)
        .session();
    assert!(broken.is_err());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn without_a_file_the_given_config_is_used() {
    let session = linterna::play::<SpeedGame>(SpeedConfig { speed: 5 })
        .seed(4)
        .session()
        .unwrap();
    assert_eq!(session.state().speed, 5);
}
