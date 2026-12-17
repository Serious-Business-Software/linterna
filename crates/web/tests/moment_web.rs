//! Moment links in the browser player (ML-4): a link to a tick of a run opens there with the expected state hash and
//! verdict, through the same path the player starts from.

use fixed::StateHash;
use game::moment::{MomentLink, MomentSource, run_of};
use game::session::Session;
use game::{Inputs, PlayerInput};
use runtime::config::{Common, session_at};

const PONG: &str = include_str!("../../pong/pong.json");

fn bots(ticks: u32) -> Session<pong::Pong> {
    let common = Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        ..Common::default()
    };
    session_at::<pong::Pong>(PONG, &common, ticks).unwrap()
}

#[test]
fn a_link_lands_on_the_exact_tick_with_the_desktop_hash() {
    let mut session = bots(600);
    session.seek(240).unwrap();
    let link = web::moment::link_of(&session).unwrap();
    assert!(link.starts_with("moment=1&tick=240&end="), "{link}");
    let report = web::open_moment("pong", &link, None).unwrap();
    assert_eq!(report.tick, 240);
    assert_eq!(report.hash, web::pong_bot_hash(240));
    assert_eq!(report.verdict, "valid");
    assert_eq!(
        web::moment_report("pong", &format!("#{link}"), ""),
        format!(
            "{{\"tick\":240,\"hash\":\"{}\",\"verdict\":\"valid\"}}",
            web::pong_bot_hash(240)
        )
    );
    assert_eq!(web::moment_file(&link), "");
}

fn played(ticks: u32) -> Session<pong::Pong> {
    let mut s =
        Session::<pong::Pong>::from_json(serde_json::from_str(PONG).unwrap(), 5, 60).unwrap();
    for t in 0..ticks {
        let mut i = Inputs::default();
        i.players[0] = PlayerInput {
            axis: [0, [1, 1, 0, -1][(t / 20 % 4) as usize]],
            buttons: 0,
        };
        s.step(&i);
    }
    s
}

#[test]
fn a_played_run_opens_mid_way_with_its_state() {
    let mut session = played(900);
    session.seek(450).unwrap();
    let link = web::moment::link_of(&session).unwrap();
    let report = web::open_moment("pong", &link, None).unwrap();
    assert_eq!(report.tick, 450);
    assert_eq!(report.hash, played(450).hash().to_hex());
    assert_eq!(report.verdict, "valid");
    let (opened, _) = web::moment::moment_session::<pong::Pong>(&link, None).unwrap();
    assert_eq!(opened.tick_index(), 450);
    assert_eq!(opened.record(), session.record());
}

#[test]
fn a_run_that_misses_its_hash_is_reported_invalid() {
    let session = bots(120);
    let link = web::moment::link_of(&session).unwrap();
    let end = session.hash().to_hex();
    let wrong = link.replace(&format!("end={end}"), "end=0000000000000000");
    let report = web::open_moment("pong", &wrong, None).unwrap();
    assert_eq!(report.verdict, "invalid");
    assert_eq!(report.hash, end);
}

#[test]
fn file_links_are_fetched_from_next_to_the_page() {
    let session = bots(60);
    let (run, end) = run_of(&session).unwrap();
    let fragment = MomentLink {
        tick: 30,
        end,
        source: MomentSource::File("pong-run.json".into()),
    }
    .to_fragment()
    .unwrap();
    assert_eq!(web::moment_file(&fragment), "replays/pong-run.json");
    assert!(web::open_moment("pong", &fragment, None).is_err());
    let report = web::open_moment("pong", &fragment, Some(&run.to_json())).unwrap();
    assert_eq!((report.tick, report.verdict), (30, "valid"));
    assert_eq!(report.hash, web::pong_bot_hash(30));
    let replay = serde_json::to_string(&session.record()).unwrap();
    assert_eq!(
        web::open_moment("pong", &fragment, Some(&replay)).unwrap(),
        report
    );
}

#[test]
fn bad_links_and_games_are_errors() {
    let link = web::moment::link_of(&bots(30)).unwrap();
    assert!(web::open_moment("lantern", &link, None).is_err());
    assert!(web::open_moment("no-such-game", &link, None).is_err());
    assert!(web::moment_report("pong", "moment=9", "").starts_with("error: "));
    assert!(
        web::moment_file("moment=1&tick=0&end=0000000000000000&file=../x.json")
            .starts_with("error: ")
    );
    let past = link.replace("tick=30", "tick=31");
    assert!(web::open_moment("pong", &past, None).is_err());
    assert!(web::open_moment("pong", "", Some("{}")).is_err());
    let _ = StateHash::default();
}
