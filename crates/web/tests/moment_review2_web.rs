//! Review round 2 (ML-11c): the browser player's end watch follows a rewind (an end the rewound ticks reported goes,
//! an end at or before the cursor stays, a branch drops the old future's ends), and a link copied while a `file`
//! moment plays back points at the same file.

use game::Inputs;
use game::ctx::Event;
use game::moment::{MomentLink, MomentSource, ReplayStore, run_of};
use runtime::config::{Common, session_at};
use web::EndHistory;
use web::moment::{MomentPlay, moment_session};

fn end_at(tick: u32) -> Vec<Event> {
    vec![Event {
        kind: "win",
        id: tick,
        value: 0,
    }]
}

#[test]
fn the_end_watch_follows_a_rewind_and_a_branch() {
    let mut ends = EndHistory::default();
    let none = Inputs::default();
    for tick in 1..=20 {
        let events = if tick == 10 { end_at(10) } else { Vec::new() };
        ends.after_step(&none, &events, tick);
    }
    assert_eq!(ends.ended().map(|e| e.id), Some(10));
    ends.at(20);
    assert_eq!(ends.ended().map(|e| e.id), Some(10));
    ends.at(5);
    assert_eq!(ends.ended(), None);
    ends.at(15);
    assert_eq!(ends.ended().map(|e| e.id), Some(10));
    ends.at(5);
    for tick in 6..=20 {
        ends.after_step(&none, &[], tick);
    }
    assert_eq!(ends.ended(), None);
    ends.at(15);
    assert_eq!(ends.ended(), None);
}

struct Shelf(Vec<(String, String)>);

impl ReplayStore for Shelf {
    fn locate(&self, reference: &str) -> Result<String, game::moment::MomentError> {
        Ok(format!("replays/{reference}"))
    }
    fn keep(&mut self, reference: &str, json: &str) -> Result<(), game::moment::MomentError> {
        self.0.push((reference.to_string(), json.to_string()));
        Ok(())
    }
}

#[test]
fn a_link_copied_while_a_file_moment_plays_names_the_same_file() {
    let common = Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        ..Common::default()
    };
    let recorded =
        session_at::<pong::Pong>(include_str!("../../pong/pong.json"), &common, 300).unwrap();
    let (run, end) = run_of(&recorded).unwrap();
    let mut shelf = Shelf(Vec::new());
    let reference = game::moment::reference_for(&run, end);
    shelf.keep(&reference, &run.to_json()).unwrap();
    let fragment = MomentLink {
        tick: 100,
        end,
        source: MomentSource::File(reference.clone()),
    }
    .to_fragment()
    .unwrap();
    let text = shelf.0[0].1.clone();
    let (mut session, verdict) = moment_session::<pong::Pong>(&fragment, Some(&text)).unwrap();
    let play = MomentPlay::from_link(&fragment, &session, verdict);
    while session.tick_index() < 150 {
        let input = play.input(session.tick_index(), Inputs::default()).unwrap();
        session.step(&input);
    }
    let copied = MomentLink::parse(&play.link(&session).unwrap()).unwrap();
    assert_eq!(copied.tick, 150);
    assert_eq!(copied.end, end);
    assert_eq!(copied.source, MomentSource::File(reference));
}
