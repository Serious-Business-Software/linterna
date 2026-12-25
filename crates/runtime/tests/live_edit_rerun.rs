//! OT-3, conformance tests 5 (the `runtime` part) and 6: a config the game refuses changes nothing; a game that does
//! not retune runs its recorded inputs again on the new config, a slice at a time, or restarts at tick 0.

#[allow(dead_code)]
mod live_edit_game;

use game::Inputs;
use game::launch::LocalDate;
use game::session::Session;
use live_edit_game::*;
use runtime::launch::{LiveEdit, NoRerun, RERUN_MAX_TICKS};
use serde_json::json;
use services::ServiceHost;
use std::time::Duration;

/// A clock on which every look takes `ms` milliseconds.
fn clock(ms: u64) -> impl FnMut() -> Duration {
    let mut now = 0;
    move || {
        now += ms;
        Duration::from_millis(now)
    }
}

/// Runs the re-run in progress to its end and gives the number of frames it took.
fn finish(live: &mut Live<false>, ms: u64) -> u32 {
    for frame in 1..=2000 {
        if live.advance_rerun(clock(ms)) {
            return frame;
        }
    }
    panic!("the re-run did not end: {:?}", live.rerun());
}

/// The session a fresh game on `config` gives with the inputs `play` steps.
fn fresh(config: [u32; 2], ticks: u32, win: u32) -> Session<Walker<false>> {
    let mut session = session::<false>(config, 2);
    for tick in 0..ticks {
        session.step(&input(tick, win));
    }
    session
}

#[test]
fn a_refused_value_changes_nothing() {
    let mut live = plain::<false>([3, 0]);
    play(&mut live, 40, 0);
    let hash = live.session().hash();
    for bad in [json!([0, 0]), json!([101, 0]), json!(["fast", 0]), json!(7)] {
        let why = live.edit_config(bad.clone()).unwrap_err().to_string();
        assert!(!why.is_empty());
        assert!(live.try_config(bad).is_err());
        assert_eq!(live.session().hash(), hash);
        assert_eq!(live.session().tick_index(), 40);
        assert_eq!(live.config(), &json!([3, 0]));
        assert_eq!(live.session().config_json(), &json!([3, 0]));
        assert!(live.rerun().is_none() && live.before_edits().is_none());
        assert!(!live.take_cycled());
    }
    let why = live.edit_config(json!([0, 0])).unwrap_err().to_string();
    assert!(why.contains("speed: must be 1 to 100"), "{why}");
}

#[test]
fn a_rerun_equals_a_fresh_session_with_the_same_inputs() {
    let mut live = plain::<false>([3, 0]);
    play(&mut live, 600, 0);
    let before = live.session().record();
    INITS.set(0);
    assert_eq!(
        live.edit_config(json!([60, 0])).unwrap(),
        LiveEdit::Rerunning
    );
    assert_eq!(INITS.get(), 1);
    assert_eq!(
        live.session().hash().to_hex(),
        *before.hashes.last().unwrap()
    );
    assert_eq!(live.rerun(), Some([0, 600]));
    assert!(!live.advance_rerun(clock(1)));
    assert_eq!(live.rerun(), Some([8, 600]));
    finish(&mut live, 1);
    assert!(live.take_cycled());

    let fresh = fresh([60, 0], 600, 0);
    assert_eq!(live.session().hash(), fresh.hash());
    assert_eq!(live.session().record(), fresh.record());
    assert_eq!(live.session().seed(), SEED);
    assert_eq!(live.session().launch(), Some(&context(2)));
    assert!(live.session().content().file("fast.txt").is_some());
    verifies(live.session());
    let kept = live.before_edits().unwrap();
    assert_eq!(kept.record(), before);
    verifies(kept);
    live.forget_before_edits();
    assert!(live.before_edits().is_none());
}

#[test]
fn a_tick_slower_than_a_slice_still_makes_progress() {
    let mut live = plain::<false>([3, 0]);
    play(&mut live, 50, 0);
    live.edit_config(json!([4, 0])).unwrap();
    assert_eq!(finish(&mut live, 20), 50);
    assert_eq!(live.session().hash(), fresh([4, 0], 50, 0).hash());
}

#[test]
fn a_newer_edit_wins_and_a_refused_one_does_not_stop_a_rerun() {
    let mut live = plain::<false>([3, 0]);
    play(&mut live, 100, 0);
    live.edit_config(json!([4, 0])).unwrap();
    live.advance_rerun(clock(1));
    assert!(live.edit_config(json!([0, 0])).is_err());
    assert_eq!(live.rerun(), Some([8, 100]));
    assert_eq!(live.config(), &json!([4, 0]));
    assert_eq!(
        live.edit_config(json!([5, 0])).unwrap(),
        LiveEdit::Rerunning
    );
    assert_eq!(live.rerun(), Some([0, 100]));
    finish(&mut live, 1);
    assert_eq!(live.session().record(), fresh([5, 0], 100, 0).record());

    let now = live.session().hash();
    live.edit_config(json!([6, 0])).unwrap();
    live.advance_rerun(clock(1));
    assert_eq!(
        live.edit_config(json!([5, 0])).unwrap(),
        LiveEdit::Unchanged
    );
    assert!(live.rerun().is_none() && !live.advance_rerun(clock(1)));
    assert_eq!(
        (live.session().hash(), live.config()),
        (now, &json!([5, 0]))
    );
}

#[test]
fn a_rerun_stops_at_an_earlier_end_and_leaves_the_new_session_pending() {
    let mut live = launched::<false>([1, 400]);
    play(&mut live, 200, 50);
    let writes = live.driver().unwrap().store().unwrap().writes;
    assert_eq!(writes, 4);
    live.edit_config(json!([10, 400])).unwrap();
    finish(&mut live, 1);
    let end = live.session().tick_index();
    assert!(end < 100, "{end}");
    assert_eq!(live.session().state().at, 400);
    assert_eq!(live.driver().unwrap().store().unwrap().writes, writes);
    assert!(live.take_cycled());
    assert!(live.begin_tick());
    let state = live.session().state();
    assert_eq!((state.entry, state.speed, state.wins), (4, 10, 9));
}

#[test]
fn an_end_the_new_config_never_reaches_is_no_longer_pending() {
    let mut live = launched::<false>([10, 400]);
    while !live.session().events().iter().any(|e| e.id == 4) {
        play(&mut live, 1, 0);
    }
    let end = live.session().tick_index();
    live.edit_config(json!([1, 400])).unwrap();
    finish(&mut live, 1);
    assert_eq!(live.session().tick_index(), end);
    assert!(!live.begin_tick());
}

#[test]
fn a_rerun_follows_a_live_session_that_moves() {
    let mut live = plain::<false>([3, 0]);
    play(&mut live, 100, 0);
    live.edit_config(json!([4, 0])).unwrap();
    for _ in 0..5 {
        live.advance_rerun(clock(1));
    }
    live.seek(20).unwrap();
    assert_eq!(live.rerun(), Some([20, 20]));
    live.step(&Inputs::default());
    finish(&mut live, 1);
    let mut expected = fresh([4, 0], 20, 0);
    expected.step(&Inputs::default());
    assert_eq!(live.session().record(), expected.record());
}

/// The kept seed, date, entry and packs, at tick 0 on speed 60, with `wins` from the profile.
fn restarted(live: &mut Live<false>, wins: u64) {
    assert!(live.take_cycled() && live.rerun().is_none());
    let session = live.session();
    assert_eq!((session.tick_index(), session.seed()), (0, SEED));
    let state = session.state();
    assert_eq!((state.speed, state.at, state.fast), (60, 0, true));
    assert_eq!((state.day, state.entry), (20_261_211, 2));
    assert_eq!(state.wins, wins);
    assert_eq!(live.config(), &json!([60, 0]));
    assert!(live.before_edits().is_some_and(|s| s.state().speed == 3));
    play(live, 30, 0);
    verifies(live.session());
}

fn restarts(mut live: Live<false>, why: NoRerun, wins: u64) {
    INITS.set(0);
    assert_eq!(
        live.edit_config(json!([60, 0])).unwrap(),
        LiveEdit::Restarted(why)
    );
    assert_eq!(INITS.get(), 1);
    restarted(&mut live, wins);
}

#[test]
fn a_session_that_cannot_run_again_restarts() {
    let mut long = plain::<false>([3, 0]);
    play(&mut long, RERUN_MAX_TICKS, 0);
    assert_eq!(
        long.edit_config(json!([4, 0])).unwrap(),
        LiveEdit::Rerunning
    );
    long.edit_config(json!([3, 0])).unwrap();
    play(&mut long, 1, 0);
    restarts(long, NoRerun::TooLong, 5);

    let mut edited = session::<false>([3, 0], 2);
    edited.with_state(|state| state.at = 7);
    restarts(
        Live::from_session(edited, None, 60).unwrap(),
        NoRerun::Edited,
        5,
    );

    let mut hosted = plain::<false>([3, 0]);
    hosted.set_services(Some(ServiceHost::new()));
    play(&mut hosted, 10, 0);
    restarts(hosted, NoRerun::Services, 5);
}

#[test]
fn a_restarted_save_takes_the_newest_profile_and_keeps_the_rest() {
    let mut live = launched::<false>([3, 0]);
    let mut saved = session::<false>([3, 0], 2);
    saved.step(&input(1, 0));
    let state = saved.state().clone();
    let launch = Some(context(2));
    let saved = Session::resume_in(json!([3, 0]), SEED, 1, state, launch, packs(), 60).unwrap();
    live.load(saved).unwrap();
    live.take_cycled();
    play(&mut live, 20, 10);
    assert_eq!(live.session().state().wins, 7);
    restarts(live, NoRerun::Resumed, 7);
}

#[test]
fn restart_ends_a_rerun_on_the_new_config() {
    let mut live = plain::<false>([3, 0]);
    play(&mut live, 100, 0);
    live.edit_config(json!([60, 0])).unwrap();
    live.advance_rerun(clock(1));
    live.restart().unwrap();
    restarted(&mut live, 5);
}

#[test]
fn a_recording_takes_no_edit() {
    let mut live = Live::playback(session::<false>([3, 0], 2));
    assert!(live.edit_config(json!([4, 0])).is_err());
    assert!(live.try_config(json!([4, 0])).is_err());
    assert!(live.restart().is_err());
    assert_eq!(live.session().state().speed, 3);
    assert_eq!(
        live.session().launch().and_then(|l| l.date),
        LocalDate::new(2026, 12, 11)
    );
}
