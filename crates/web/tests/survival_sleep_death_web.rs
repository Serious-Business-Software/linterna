//! Browser build path for survival sleep fast-forward, death reporting and hash-for-hash replay.

use game::session::Session;
use game::{Inputs, Shell, ShellPhase, buttons};
use survival::{RunConfig, SurvivalRun};
use web::{END_EVENTS, EndWatch, Ended};

fn button(bits: u16) -> Inputs {
    let mut input = Inputs::default();
    input.players[0].buttons = bits;
    input
}

#[test]
fn web_end_watch_and_status_report_survival_death_and_sleep() {
    assert!(END_EVENTS.contains(&"died"));
    assert_eq!(
        web::status_json_with_sleep(12, "0123456789abcdef", None, None, true),
        r#"{"tick":12,"hash":"0123456789abcdef","checkpoint":null,"ended":null,"sleeping":true}"#
    );
    let ended = Ended {
        kind: "died",
        id: 42,
        tick: 90,
    };
    assert_eq!(
        web::status_json_with_sleep(90, "fedcba9876543210", None, Some(ended), false),
        r#"{"tick":90,"hash":"fedcba9876543210","checkpoint":null,"ended":{"kind":"died","id":42,"tick":90},"sleeping":false}"#
    );

    let config = RunConfig {
        day_ticks: 40,
        zombie_cap: 30,
        wave_interval: 1,
        ..RunConfig::default()
    };
    let mut session = Session::<SurvivalRun>::new(config, 42, 30).unwrap();
    let mut watch = EndWatch::default();
    for step in 0..2_500 {
        let mut input = Inputs::default();
        if step < 140 {
            input.players[0].axis = [-1, 0];
        } else if step == 160 {
            input.players[0].buttons = buttons::SLEEP;
        }
        session.step(&input);
        watch.after_step(&input, session.events(), session.tick_index());
        if session.state().is_dead() {
            break;
        }
    }
    assert!(session.state().is_dead());
    let observed = watch.ended().expect("EndWatch must catch survival death");
    assert_eq!(observed.kind, "died");
    assert_eq!(observed.id, 42);
    assert_eq!(observed.tick, session.tick_index());

    // Bare survival death replay verifies hash-for-hash through the web crate.
    assert_eq!(
        web::verify_survival_replay(&session.record()).unwrap(),
        session.hash().to_hex()
    );
    assert!(web::survival_replay_hash("{").starts_with("error:"));
}

#[test]
fn web_replays_a_shell_survival_death_save_hash_for_hash() {
    let config = RunConfig {
        day_ticks: 40,
        zombie_cap: 30,
        wave_interval: 1,
        ..RunConfig::default()
    };
    let mut session = Session::<Shell<SurvivalRun>>::new(config, 42, 30).unwrap();
    session.step(&button(buttons::START));
    assert_eq!(session.state().phase(), ShellPhase::Playing);

    for step in 0..2_500 {
        let mut input = Inputs::default();
        if step < 140 {
            input.players[0].axis = [-1, 0];
        } else if step == 160 {
            input.players[0].buttons = buttons::SLEEP;
        }
        session.step(&input);
        if session.state().phase() == ShellPhase::Ended {
            break;
        }
    }
    assert_eq!(session.state().phase(), ShellPhase::Ended);
    let desktop_hash = session.hash().to_hex();
    let save_json = session.state().save().to_json().unwrap();
    assert_eq!(web::survival_save_hash(&save_json), desktop_hash);
    assert!(web::survival_save_hash("{").starts_with("error:"));
}
