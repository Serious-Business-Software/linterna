//! Conformance test 7 of the UI toolkit contract: the fixture game driven through every screen by recorded UI
//! actions alone. Its saved replay verifies, seeking into a modal and stepping on matches the first run, and a fork
//! diverges only after its own actions.

mod support;

use game::Inputs;
use game::replay::{load_game_replay, verify};
use game::widget::Rejection;
use game::{UiAction, UiText, UiTree};
use support::*;

/// The script, with the tick of each input that matters to the assertions.
struct Script {
    inputs: Vec<Inputs>,
    skill: usize,
    out_of_scope: usize,
    discard_open: usize,
}

fn script() -> Script {
    use UiAction::*;
    let mut inputs = Vec::new();
    let mut push = |i: Inputs| {
        inputs.push(i);
        inputs.push(Inputs::default());
        inputs.len() - 2
    };
    // Settings: every tab, the slider, both toggles, then back.
    push(act(Focus(SETTINGS)));
    push(act(Activate(SETTINGS)));
    push(act(Set(VOLUME, 30_000)));
    push(act(Activate(MUTE)));
    push(act(Set(TABS, 1)));
    push(act(Activate(FULLSCREEN)));
    push(act(Set(TABS, 9)));
    push(act(Back));
    // Inventory: pick up and put down, drag to armour, discard through the confirm dialog.
    push(act(Activate(INVENTORY)));
    push(act(Activate(bag_slot(0))));
    push(act(Activate(HAND)));
    push(act(Move {
        from: bag_slot(1),
        to: BODY,
    }));
    let discard_open = push(act(Alternate(bag_slot(2))));
    push(act(Activate(YES)));
    push(act(Back));
    // The name screen: a name longer than the field, sent in two chunks and cut to the field.
    push(act(Activate(RENAME)));
    push(act(Activate(NAME_FIELD)));
    for (text, last) in [("Ada the ", false), ("Unbowed Lamp", true)] {
        let chunk = UiText::new(text).unwrap();
        push(act(Text {
            field: NAME_FIELD,
            chunk,
            last,
        }));
    }
    push(act(Activate(NAME_OK)));
    // Tactics: the disabled skill is refused.
    push(act(Activate(PLAY)));
    push(act(Activate(ATTACK)));
    let skill = push(act(Activate(SKILL)));
    push(act(Activate(WAIT)));
    push(act(Back));
    // Quit, refuse once, then confirm.
    push(act(Activate(QUIT)));
    let out_of_scope = push(act(Activate(PLAY)));
    push(act(Activate(NO)));
    push(act(Activate(QUIT)));
    push(act(Activate(YES)));
    Script {
        inputs,
        skill,
        out_of_scope,
        discard_open,
    }
}

#[test]
fn every_fixture_screen_declares_cleanly() {
    for (name, state) in every_screen() {
        let tree = UiTree::of::<Showcase>(&state);
        assert!(!tree.is_empty(), "{name}");
        assert_eq!(tree.warnings(), &[], "{name}");
        assert!(tree.captures_navigation(), "{name}");
    }
}

#[test]
fn the_script_reaches_every_screen_by_ui_actions_alone() {
    let script = script();
    let mut session = new_session();
    let mut rejected = Vec::new();
    for (tick, inputs) in script.inputs.iter().enumerate() {
        session.step(inputs);
        if let Some(r) = session.ui_rejection() {
            rejected.push((tick, r));
        }
    }
    assert_eq!(
        rejected,
        vec![
            (script.skill, Rejection::Disabled),
            (script.out_of_scope, Rejection::OutOfScope),
        ]
    );
    let s = session.state();
    assert!(s.quit && s.muted && s.fullscreen);
    assert_eq!((s.volume, s.tab), (32_768, 2));
    assert_eq!(
        s.slots[BAG_SLOTS].map(|i| i.kind),
        Some(1),
        "the sword is in hand"
    );
    assert_eq!(
        s.slots[BAG_SLOTS + 1].map(|i| i.kind),
        Some(2),
        "the shield is worn"
    );
    assert_eq!(s.slots[0..3], [None, None, None]);
    assert_eq!(s.name, "Ada the Unbowed ");
    assert_eq!((s.attacks, s.turn), (1, 2));
    assert_eq!((s.screen, s.confirm), (Screen::Title, None));
}

#[test]
fn a_saved_menu_replay_verifies_and_records_only_checked_actions() {
    let script = script();
    let mut session = new_session();
    for inputs in &script.inputs {
        session.step(inputs);
    }
    let replay = session.record();
    assert_eq!(replay.inputs.len(), script.inputs.len());
    assert_eq!(replay.inputs[script.skill].ui, None);
    assert_eq!(replay.inputs[script.out_of_scope].ui, None);
    assert_eq!(
        replay.inputs[script.discard_open],
        script.inputs[script.discard_open]
    );
    assert!(verify::<Showcase>(&replay).unwrap().is_none());
    let json = serde_json::to_string(&replay).unwrap();
    let loaded = load_game_replay(&json).unwrap();
    assert_eq!(loaded, replay);
    assert!(verify::<Showcase>(&loaded).unwrap().is_none());
}

#[test]
fn seeking_into_a_modal_and_stepping_on_matches() {
    let script = script();
    let mut first = new_session();
    let hashes: Vec<_> = script.inputs.iter().map(|i| first.step(i)).collect();
    let open = script.discard_open as u32 + 1;
    let mut seeker = new_session();
    for inputs in &script.inputs {
        seeker.step(inputs);
    }
    assert_eq!(seeker.seek(open).unwrap(), hashes[open as usize - 1]);
    assert_eq!(seeker.state().confirm, Some(Ask::Discard(2)));
    let tree = UiTree::of::<Showcase>(seeker.state());
    assert!(tree.get(YES).is_some() && tree.get(NO).is_some());
    for (tick, inputs) in script.inputs.iter().enumerate().skip(open as usize) {
        assert_eq!(seeker.step(inputs), hashes[tick], "tick {tick}");
    }
    assert_eq!(seeker.state(), first.state());
}

#[test]
fn a_fork_diverges_only_after_its_own_actions() {
    let script = script();
    let mut first = new_session();
    // After the discard dialog opens and one idle tick, the script's next input is Yes.
    let open = script.discard_open + 2;
    let hashes: Vec<_> = script.inputs.iter().map(|i| first.step(i)).collect();
    let mut base = new_session();
    for inputs in &script.inputs[..open] {
        base.step(inputs);
    }
    let mut fork = base.clone();
    assert_eq!(fork.hash(), hashes[open - 1]);
    // The fork keeps the item; the base throws it away as the script did.
    let kept = fork.step(&act(UiAction::Activate(NO)));
    let thrown = base.step(&script.inputs[open]);
    assert_eq!(thrown, hashes[open]);
    assert_ne!(kept, thrown);
    assert_eq!(fork.state().slots[2].map(|i| i.kind), Some(0));
    assert_eq!(base.state().slots[2], None);
    assert_eq!(fork.state().confirm, None);
    // Stepping the original never moved: it still verifies against its first run.
    for (tick, inputs) in script.inputs.iter().enumerate().skip(open + 1) {
        assert_eq!(base.step(inputs), hashes[tick], "tick {tick}");
    }
    assert!(verify::<Showcase>(&base.record()).unwrap().is_none());
    assert!(verify::<Showcase>(&fork.record()).unwrap().is_none());
}
