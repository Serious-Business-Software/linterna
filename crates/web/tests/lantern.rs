//! The browser must print this hash for Lantern. It was produced by the desktop command
//! `linterna game-run lantern --ticks 600 --set /bot=true`.

use app::game_cmd::{Common, GameCommand};
use app::registry::run_command;

const LANTERN_DESKTOP_HASH_AFTER_600_TICKS: &str = "e8aecd14507a9b7f";

#[test]
fn lantern_is_a_web_game_with_its_own_checkpoint() {
    assert!(web::GAMES.contains(&"lantern"));
    assert_eq!(web::checkpoint_tick("lantern"), 600);
    assert_eq!(web::checkpoint_tick("pong"), web::CHECKPOINT_TICK);
}

#[test]
fn the_lantern_web_hash_matches_the_pinned_desktop_hash() {
    assert_eq!(
        web::lantern_bot_hash(600),
        LANTERN_DESKTOP_HASH_AFTER_600_TICKS
    );
    for ticks in [0, 1, 100, 240] {
        let common = Common {
            sets: vec!["/bot=true".into()],
            ..Common::default()
        };
        let cmd = GameCommand::Run {
            common,
            ticks,
            record: None,
        };
        let json = run_command("lantern", cmd).unwrap().unwrap();
        assert_eq!(json["hash"], web::lantern_bot_hash(ticks), "{ticks} ticks");
    }
}
