//! Rewind in the browser player (ML-8): the build says whether it has rewind, and rewinding a moment while it plays
//! back and playing on reaches the run's recorded end, because playback keeps feeding the recording.

use game::Inputs;
use runtime::config::{Common, session_at};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::rewind::Rewind;
use web::moment::{MomentPlay, moment_session};

#[test]
fn development_builds_have_rewind() {
    let expected = cfg!(debug_assertions) || cfg!(feature = "rewind");
    assert_eq!(
        std::hint::black_box(web::rewind_available()),
        expected,
        "on in debug builds or with the rewind feature, off otherwise"
    );
}

#[test]
fn a_rewound_moment_plays_back_to_its_recorded_end() {
    let common = Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        ..Common::default()
    };
    let mut recorded =
        session_at::<pong::Pong>(include_str!("../../pong/pong.json"), &common, 600).unwrap();
    recorded.seek(240).unwrap();
    let link = web::moment::link_of(&recorded).unwrap();
    let (session, verdict) = moment_session::<pong::Pong>(&link, None).unwrap();
    let play = MomentPlay::playback(&session, verdict);
    let mut live: LiveSession<pong::Pong, MemoryProfile, ScriptedClock> =
        LiveSession::playback(session);
    let mut rewind = Rewind::<pong::Pong>::new();
    let step = |live: &mut LiveSession<_, _, _>, rewind: &mut Rewind<_>, until: u32| {
        while live.session().tick_index() < until {
            let tick = live.session().tick_index();
            let input = play.input(tick, Inputs::default()).unwrap();
            live.step(&input);
            rewind.after_step();
        }
    };
    step(&mut live, &mut rewind, 400);
    rewind.open(&live);
    rewind.seek(&mut live, 300).unwrap();
    assert_eq!(live.session().hash().to_hex(), web::pong_bot_hash(300));
    rewind.resume();
    step(&mut live, &mut rewind, 600);
    assert_eq!(live.session().hash().to_hex(), web::pong_bot_hash(600));
    assert_eq!(play.input(600, Inputs::default()), None);
}
