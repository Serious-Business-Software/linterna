//! Moment playback in the browser player (ML-5): a moment opens paused at its tick and plays its own recording on
//! to the end, reaching the run's final hash, while live play takes the live input.

use game::Inputs;
use runtime::config::{Common, session_at};
use web::moment::{MomentPlay, moment_session, status_with_moment};

fn bots(ticks: u32) -> game::session::Session<pong::Pong> {
    let common = Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        ..Common::default()
    };
    session_at::<pong::Pong>(include_str!("../../pong/pong.json"), &common, ticks).unwrap()
}

#[test]
fn playback_runs_the_recording_on_to_its_end() {
    let mut recorded = bots(600);
    recorded.seek(240).unwrap();
    let link = web::moment::link_of(&recorded).unwrap();
    let (mut session, verdict) = moment_session::<pong::Pong>(&link, None).unwrap();
    let play = MomentPlay::playback(&session, verdict);
    assert!(play.is_playback());
    assert_eq!(play.verdict(), Some("valid"));
    let mut wild = Inputs::default();
    wild.players[0].buttons = 0xffff;
    while let Some(input) = play.input(session.tick_index(), wild) {
        session.step(&input);
    }
    assert_eq!(session.tick_index(), 600);
    assert_eq!(session.hash().to_hex(), web::pong_bot_hash(600));
    assert_eq!(play.input(600, wild), None);
}

#[test]
fn live_play_takes_the_live_input() {
    let play = MomentPlay::live();
    let mut wild = Inputs::default();
    wild.players[1].axis = [1, -1];
    assert!(!play.is_playback());
    assert_eq!(play.verdict(), None);
    assert_eq!(play.input(12_345, wild), Some(wild));
}

#[test]
fn status_reports_pause_and_verdict() {
    let base = web::status_json_with_sleep(240, "00000000000000ff", None, None, false);
    let json: serde_json::Value =
        serde_json::from_str(&status_with_moment(&base, true, Some("valid"))).unwrap();
    assert_eq!(json["tick"], 240);
    assert_eq!(json["paused"], true);
    assert_eq!(json["verdict"], "valid");
    let json: serde_json::Value =
        serde_json::from_str(&status_with_moment(&base, false, None)).unwrap();
    assert_eq!(json["paused"], false);
    assert!(json["verdict"].is_null());
}
