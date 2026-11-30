//! The browser must print this hash. It was produced by the desktop command
//! `linterna game-run pong --ticks 3600 --set /p1="bot" --set /p2="bot"`.

use app::game_cmd::{Common, GameCommand};
use app::registry::run_command;

const DESKTOP_HASH_AFTER_3600_TICKS: &str = "125a5681757a3348";

#[test]
fn the_web_hash_matches_the_pinned_desktop_hash() {
    assert_eq!(web::pong_bot_hash(3600), DESKTOP_HASH_AFTER_3600_TICKS);
}

#[test]
fn the_web_hash_matches_the_desktop_command_at_other_lengths() {
    for ticks in [0, 1, 600] {
        let common = Common {
            sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
            ..Common::default()
        };
        let cmd = GameCommand::Run {
            common,
            ticks,
            record: None,
        };
        let json = run_command("pong", cmd).unwrap().unwrap();
        assert_eq!(json["hash"], web::pong_bot_hash(ticks), "{ticks} ticks");
    }
}
