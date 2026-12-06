use app::game_cmd::{Common, session_at};
use game::Inputs;

const DEFAULT: &str = include_str!("../../pong/pong.json");

fn bots() -> Common {
    Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        ..Common::default()
    }
}

#[test]
fn a_bot_match_stepped_in_uneven_frames_has_the_same_hash_at_tick_3600() {
    // Frames run between 0 and 8 ticks; however they are paced, the state at tick 3600 is the same.
    for pacing in [&[1usize][..], &[8], &[3, 0, 5, 8, 1, 2], &[7, 7, 1]] {
        let mut session = session_at::<pong::Pong>(DEFAULT, &bots(), 0).unwrap();
        let mut at_checkpoint = None;
        'run: for n in pacing.iter().cycle() {
            for _ in 0..*n {
                session.step(&Inputs::default());
                if session.tick_index() == web::CHECKPOINT_TICK {
                    at_checkpoint = Some(session.hash().to_hex());
                    break 'run;
                }
            }
        }
        assert_eq!(
            at_checkpoint.unwrap(),
            web::pong_bot_hash(3600),
            "pacing {pacing:?}"
        );
    }
}

#[test]
fn the_status_json_has_tick_hash_and_checkpoint() {
    assert_eq!(
        web::status_json(12, "0123456789abcdef", None),
        r#"{"tick":12,"hash":"0123456789abcdef","checkpoint":null}"#
    );
    assert_eq!(
        web::status_json(3700, "ffffffffffffffff", Some("125a5681757a3348")),
        r#"{"tick":3700,"hash":"ffffffffffffffff","checkpoint":"125a5681757a3348"}"#
    );
    assert_eq!(web::CHECKPOINT_TICK, 3600);
}
