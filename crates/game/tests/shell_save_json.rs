//! Shell run-end phases, tick scaling, run seed accessors and replay-based save JSON helpers.

mod toy;

use game::session::Session;
use game::{Game, Inputs, RunEnd, SaveSlot, Shell, ShellPhase, buttons};
use toy::{Toy, ToyConfig};

fn start_input() -> Inputs {
    let mut input = Inputs::default();
    input.players[0].buttons = buttons::START;
    input
}

#[test]
fn shell_exposes_run_lifecycle_defaults_and_save_slot_json_round_trip() {
    let mut session = Session::<Shell<Toy>>::new(ToyConfig { start: 3 }, 41, 10).unwrap();
    assert_eq!(session.state().run_seed(), 41);
    assert_eq!(session.state().run_end(), None);
    assert_eq!(Shell::<Toy>::tick_scale(session.state()), 1);
    assert_ne!(ShellPhase::Ended, ShellPhase::Playing);
    assert_ne!(ShellPhase::Replaying, ShellPhase::Playing);

    let summary = RunEnd {
        title: "You died".into(),
        details: vec!["Days survived: 2".into(), "Seed: 41".into()],
    };
    assert_eq!(summary.title, "You died");
    assert_eq!(summary.details.len(), 2);

    session.step(&start_input());
    session.step(&Inputs::default());
    let slot = session.state().save();
    let json = slot.to_json().unwrap();
    let parsed = SaveSlot::from_json(&json).unwrap();
    assert_eq!(parsed, slot);
    let restored = Shell::<Toy>::load(parsed).unwrap();
    assert_eq!(restored.inner_hash(), session.state().inner_hash());
    assert!(SaveSlot::from_json("{").is_err());
}
