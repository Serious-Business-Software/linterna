//! Review round 1 (ML-10b): "Copy link to this moment" while a moment plays back links the run it was opened from,
//! whole, at the tick shown. Stepping the playback session must not cut the shared run short.

use game::moment::{MomentLink, MomentSource};
use runtime::config::{Common, session_at};
use web::moment::{MomentPlay, moment_session, open_moment};

fn bots(ticks: u32) -> game::session::Session<pong::Pong> {
    let common = Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        ..Common::default()
    };
    session_at::<pong::Pong>(include_str!("../../pong/pong.json"), &common, ticks).unwrap()
}

#[test]
fn a_link_copied_during_playback_keeps_the_whole_run() {
    let mut recorded = bots(600);
    recorded.seek(240).unwrap();
    let link = web::moment::link_of(&recorded).unwrap();
    let (mut session, verdict) = moment_session::<pong::Pong>(&link, None).unwrap();
    let play = MomentPlay::playback(&session, verdict);
    while session.tick_index() < 300 {
        let input = play
            .input(session.tick_index(), game::Inputs::default())
            .unwrap();
        session.step(&input);
    }
    let copied = play.link(&session).unwrap();
    let parsed = MomentLink::parse(&copied).unwrap();
    assert_eq!(parsed.tick, 300);
    let MomentSource::Run(run) = parsed.source else {
        panic!("a short run stays inline");
    };
    assert_eq!(run.inputs.len(), 600);
    let report = open_moment("pong", &copied, None).unwrap();
    assert_eq!((report.tick, report.verdict), (300, "valid"));
    assert_eq!(report.hash, web::pong_bot_hash(300));
}

#[test]
fn a_link_copied_in_live_play_is_the_session_s_own() {
    let session = bots(120);
    let play = MomentPlay::live();
    assert_eq!(play.link(&session), web::moment::link_of(&session));
}
