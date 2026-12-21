//! The Mac's App Sandbox lets a shipped game see that its author's config file is there, but not read it. The game must
//! start on the config it was built with, while a file that can be read and is wrong is still an error.

use linterna::prelude::*;
use std::path::PathBuf;

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct PaceConfig {
    pace: i32,
}

#[derive(Clone, serde::Serialize)]
struct Pace {
    pace: i32,
}

struct PaceGame;

impl Game for PaceGame {
    type Config = PaceConfig;
    type State = Pace;
    const NAME: &'static str = "pace";
    const TICK_RATE: u32 = 60;

    fn init(config: &PaceConfig, _seed: u32) -> Result<Pace, ConfigError> {
        Ok(Pace { pace: config.pace })
    }

    fn tick(_state: &mut Pace, _inputs: &Inputs, _ctx: &mut TickCtx) {}

    fn hash(state: &Pace, h: &mut StateHasher) {
        h.write_i32(state.pace);
    }

    fn draw(_state: &Pace, _out: &mut DrawList) {}

    fn view(_state: &Pace) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }
}

fn file(name: &str, text: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("linterna-{name}-{}.json", std::process::id()));
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn a_game_starts_on_its_own_config_where_the_file_cannot_be_read() {
    let path = file("unreadable-config", "{\"pace\": 3}\n");
    let closed = std::process::Command::new("chmod")
        .arg("000")
        .arg(&path)
        .status();
    assert!(closed.unwrap().success());
    // Root can still read it, and then the file's own value is right.
    let readable = std::fs::read(&path).is_ok();
    let play = linterna::play::<PaceGame>(PaceConfig { pace: 7 }).config_file(&path);
    let session = play.session().map(|s| s.state().pace);
    let _ = std::fs::remove_file(&path);
    assert_eq!(session.unwrap(), if readable { 3 } else { 7 });
}

#[test]
fn a_file_that_can_be_read_and_is_wrong_is_still_an_error() {
    let path = file("wrong-config", "{\"pace\": ");
    let play = linterna::play::<PaceGame>(PaceConfig { pace: 7 }).config_file(&path);
    let failed = play.session().is_err();
    let _ = std::fs::remove_file(&path);
    assert!(failed);
}
