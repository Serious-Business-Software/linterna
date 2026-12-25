//! OT-3, conformance test 7: a game that retunes keeps playing from the same tick with the new value.

#[allow(dead_code)]
mod live_edit_game;

use game::save::SaveFile;
use game::session::SessionError;
use game::{Event, Inputs, Signal, buttons};
use live_edit_game::*;
use runtime::clock::TickClock;
use runtime::launch::LiveEdit;
use runtime::rewind::Rewind;
use serde_json::json;
use services::{Service, ServiceHost};

/// Says 0 and then 1 once, as a service that starts does.
#[derive(Default)]
struct Radio(i64);

impl Service for Radio {
    fn name(&self) -> &'static str {
        "radio"
    }

    fn handle(&mut self, _: &Event, _: u64) {}

    fn poll(&mut self, _: u64) -> Option<Signal> {
        let value = self.0;
        self.0 += 1;
        (value < 2).then_some(Signal {
            kind: NEWS,
            id: 0,
            value,
        })
    }
}

#[test]
fn the_game_keeps_its_place_and_gets_the_new_value() {
    let mut live = plain::<true>([3, 0]);
    play(&mut live, 90, 0);
    let before = live.session().state().clone();
    INITS.set(0);
    assert_eq!(live.edit_config(json!([60, 0])).unwrap(), LiveEdit::Retuned);
    assert_eq!(INITS.get(), 1);
    assert!(!live.take_cycled() && live.rerun().is_none());
    let session = live.session();
    assert_eq!((session.tick_index(), session.seed()), (90, SEED));
    assert_eq!(session.state().speed, 60);
    assert_eq!(session.state().at, before.at);
    assert_eq!(session.config_json(), &json!([60, 0]));
    assert_eq!(live.config(), &json!([60, 0]));
    assert_eq!(session.launch().unwrap().date, context(2).date);
    assert!(session.content().file("fast.txt").is_some());
    assert!(matches!(
        session.try_record(),
        Err(SessionError::Resumed { start: 90 })
    ));
    play(&mut live, 3, 0);
    assert_eq!(live.session().state().at, before.at + 120);

    assert!(live.try_config(json!([70, 0])).unwrap());
    let kept = live.before_edits().unwrap();
    assert_eq!((kept.tick_index(), kept.state()), (90, &before));
    verifies(kept);
}

#[test]
fn a_new_value_every_frame_stops_neither_the_clock_nor_the_services() {
    let mut live = plain::<true>([1, 0]);
    let mut host = ServiceHost::new();
    host.add(Box::new(Radio::default()));
    live.set_services(Some(host));
    let mut clock = TickClock::new(60);
    let mut quiet = 0;
    for frame in 0..500 {
        let (due, _) = clock.advance(8_000_000);
        quiet = if due == 0 { quiet + 1 } else { 0 };
        assert!(quiet < 3, "no tick at frame {frame}");
        play(&mut live, due, 0);
        assert!(live.try_config(json!([1 + frame % 50, 0])).unwrap());
        assert!(!live.take_cycled());
    }
    assert_eq!(live.session().tick_index(), 240);
    assert_eq!(live.session().state().heard, 2);
}

#[test]
fn a_restart_after_a_live_edit_starts_from_the_newest_profile() {
    let mut live = launched::<true>([3, 0]);
    let (seed, date) = (live.session().seed(), live.session().state().day);
    play(&mut live, 20, 10);
    assert_eq!(live.edit_config(json!([4, 0])).unwrap(), LiveEdit::Retuned);
    play(&mut live, 10, 10);
    assert_eq!(live.session().state().wins, 8);
    live.restart().unwrap();
    assert!(live.take_cycled());
    let session = live.session();
    assert_eq!((session.tick_index(), session.seed()), (0, seed));
    let state = session.state();
    assert_eq!((state.wins, state.speed, state.day), (8, 4, date));
    live.step(&press(buttons::ACTION));
    let store = live.driver().unwrap().store().unwrap();
    assert_eq!(store.text.as_deref(), Some(&b"9"[..]));
    verifies(live.session());
}

#[test]
fn a_pending_new_session_stays_pending_and_starts_on_the_new_config() {
    let mut live = launched::<true>([3, 0]);
    live.step(&press(buttons::START));
    assert_eq!(live.edit_config(json!([4, 0])).unwrap(), LiveEdit::Retuned);
    assert!(live.begin_tick());
    let state = live.session().state();
    assert_eq!((state.entry, state.speed), (4, 4));
}

#[test]
fn a_retuned_session_is_checked_with_its_launch_context() {
    let mut live = Live::from_session(session::<true>([20, 0], 9), None, 60).unwrap();
    play(&mut live, 5, 0);
    for speed in [30, 40] {
        let edit = live.edit_config(json!([speed, 0])).unwrap();
        assert_eq!(edit, LiveEdit::Retuned);
        let why = live.edit_config(json!([5, 0])).unwrap_err().to_string();
        assert!(why.contains("must be 11 to 100"), "{why}");
        assert_eq!(live.session().state().speed, speed);
    }
}

#[test]
fn a_save_made_after_an_edit_loads_with_the_new_config() {
    let mut live = launched::<true>([3, 0]);
    play(&mut live, 20, 0);
    live.edit_config(json!([4, 0])).unwrap();
    play(&mut live, 10, 0);
    let text = SaveFile::of(live.session(), 0).unwrap().to_json();
    let hash = live.session().hash();
    let file = SaveFile::from_json(&text).unwrap();
    let loaded = file.into_session::<Walker<true>>(60).unwrap();
    assert_eq!(loaded.config_json(), &json!([4, 0]));
    assert_eq!(loaded.hash(), hash);
    live.load(loaded).unwrap();
    assert_eq!(live.session().hash(), hash);
    assert_eq!(live.config(), &json!([4, 0]));
}

#[test]
fn rewind_stops_at_the_last_edit() {
    let mut live = plain::<true>([3, 0]);
    play(&mut live, 40, 0);
    live.edit_config(json!([4, 0])).unwrap();
    let edited = live.session().hash();
    play(&mut live, 25, 0);
    let mut rewind = Rewind::new();
    rewind.open(&live);
    assert_eq!(rewind.bar(), Some([40, 65, 65]));
    assert_eq!(rewind.seek(&mut live, 0).unwrap(), edited);
    assert_eq!(live.session().tick_index(), 40);
    assert!(live.seek(39).is_err());
}

#[test]
fn a_game_that_says_no_keeps_its_state_whatever_it_did_to_the_copy() {
    let mut live = plain::<false>([3, 0]);
    play(&mut live, 40, 0);
    let (state, hash) = (live.session().state().clone(), live.session().hash());
    assert!(!live.try_config(json!([4, 0])).unwrap());
    assert_eq!(live.config(), &json!([3, 0]));
    assert!(live.rerun().is_none());
    assert_eq!(
        live.edit_config(json!([4, 0])).unwrap(),
        LiveEdit::Rerunning
    );
    assert_eq!(live.session().state(), &state);
    assert_eq!(live.session().hash(), hash);
    live.step(&Inputs::default());
    assert_eq!(live.session().state().at, state.at);
}

#[test]
fn an_edit_before_the_first_tick_is_a_live_edit_too() {
    let mut live = plain::<true>([3, 0]);
    assert_eq!(live.edit_config(json!([4, 0])).unwrap(), LiveEdit::Retuned);
    assert!(live.session().try_record().is_err());
    assert_eq!(
        live.edit_config(json!([4, 0])).unwrap(),
        LiveEdit::Unchanged
    );
}
