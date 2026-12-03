mod toy;

use game::session::Session;
use game::{Inputs, SaveSlot, Shell, ShellPhase, buttons};
use toy::{Toy, ToyConfig};

fn control(button: u16, axis: [i8; 2]) -> Inputs {
    let mut input = Inputs::default();
    input.players[0].buttons = button;
    input.players[0].axis = axis;
    input
}

fn paused() -> Session<Shell<Toy>> {
    let mut s = Session::<Shell<Toy>>::new(ToyConfig { start: 2 }, 19, 30).unwrap();
    s.step(&control(buttons::START, [0, 0]));
    for i in 0..640 {
        s.step(&control(buttons::ACTION, [(i % 3) as i8 - 1, 0]));
    }
    s.step(&control(buttons::BACK, [0, 0]));
    assert_eq!(s.state().phase(), ShellPhase::Paused);
    s
}

#[test]
fn a_json_save_restores_paused_state_and_continues_identically() {
    let mut s = paused();
    s.step(&control(0, [0, -1]));
    s.step(&control(buttons::START, [0, 0]));
    s.step(&control(0, [-1, 0]));
    s.step(&control(buttons::BACK, [0, 0]));
    let slot = s.state().save();
    assert_eq!(slot.tick, s.tick_index());
    assert_eq!(slot.inputs.len(), slot.tick as usize);
    let json = serde_json::to_vec(&slot).unwrap();
    let loaded = Shell::<Toy>::load(serde_json::from_slice(&json).unwrap()).unwrap();
    assert_eq!(loaded.inner_hash(), s.state().inner_hash());
    assert_eq!(loaded.settings().master, 90);
    assert_eq!(loaded.phase(), ShellPhase::Paused);
    let mut restored = Shell::<Toy>::load_session(loaded.save(), 30).unwrap();
    assert_eq!(restored.hash(), s.hash());
    for input in [
        Inputs::default(),
        control(buttons::START, [0, 0]),
        control(buttons::ACTION, [1, 0]),
    ] {
        assert_eq!(restored.step(&input), s.step(&input));
        assert_eq!(restored.events(), s.events());
    }
}

#[test]
fn a_seeked_session_saves_only_its_current_history() {
    let mut s = paused();
    s.seek(311).unwrap();
    s.step(&control(buttons::ACTION, [1, 1]));
    let slot = s.state().save();
    assert_eq!(slot.tick, 312);
    let restored = Shell::<Toy>::load_session(slot, 30).unwrap();
    assert_eq!(restored.tick_index(), 312);
    assert_eq!(restored.hash(), s.hash());
}

#[test]
fn a_corrupted_save_returns_an_error() {
    let original = paused().state().save();
    let mut changed_input = original.clone();
    changed_input.inputs[64] = Inputs::default();
    assert!(Shell::<Toy>::load(changed_input).is_err());

    let mut truncated = original.clone();
    truncated.inputs.pop();
    assert!(Shell::<Toy>::load(truncated).is_err());

    let mut wrong_game = original.clone();
    wrong_game.game = "other".into();
    assert!(Shell::<Toy>::load(wrong_game).is_err());

    let mut invalid_config = original.clone();
    invalid_config.config["start"] = (-2).into();
    assert!(Shell::<Toy>::load(invalid_config).is_err());

    let mut malformed_hash = original;
    malformed_hash.hash = "broken".into();
    assert!(Shell::<Toy>::load(malformed_hash).is_err());
    assert!(serde_json::from_str::<SaveSlot>("{").is_err());
}
