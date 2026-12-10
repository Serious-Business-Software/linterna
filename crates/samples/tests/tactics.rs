//! The tactics sample, driven headlessly with recorded UI actions: picking a unit opens its panel and an action menu
//! anchored beside it on the board, Attack and End turn ask first in a confirm dialog, and the enemies answer.

use linterna::game::widget::Rejection;
use linterna::prelude::*;
use linterna::ui::{Strings, Theme, UiEnv, UiView, layout};
use samples::tactics::*;

fn session() -> Session<Tactics> {
    Session::new(TacticsConfig::default(), 1, 30).unwrap()
}

fn act(s: &mut Session<Tactics>, action: UiAction) -> Option<Rejection> {
    s.step(&Inputs {
        ui: Some(action),
        ..Inputs::default()
    });
    s.ui_rejection()
}

fn activate(s: &mut Session<Tactics>, id: WidgetId) {
    assert_eq!(act(s, UiAction::Activate(id)), None, "{id:?}");
}

/// The action menu's rectangle on the virtual screen, as a headless host lays it out.
fn menu_rect(state: &TacticsState) -> [i32; 4] {
    let tree = UiTree::of::<Tactics>(state);
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let view = Tactics::view(state);
    let (laid, warnings) = layout(
        &tree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        Some(&view),
    );
    assert_eq!(warnings, vec![]);
    laid.rect(ACTIONS)
        .expect("the action menu is laid out")
        .to_px()
}

#[test]
fn picking_a_unit_opens_its_panel_and_menu() {
    let mut s = session();
    let tree = UiTree::of::<Tactics>(s.state());
    assert!(tree.get(pick(0)).is_some() && tree.get(PANEL).is_none());
    assert_eq!(
        act(&mut s, UiAction::Activate(ADVANCE)),
        Some(Rejection::Unknown)
    );
    activate(&mut s, pick(0));
    assert_eq!(s.state().selected, Some(0));
    let tree = UiTree::of::<Tactics>(s.state());
    assert!(tree.get(PANEL).is_some() && tree.get(ADVANCE).is_some());
    assert!(tree.get(pick(0)).unwrap().selected);
    // Nobody is in reach yet.
    assert!(!tree.get(ATTACK).unwrap().enabled);
    assert_eq!(
        act(&mut s, UiAction::Activate(ATTACK)),
        Some(Rejection::Disabled)
    );
}

#[test]
fn the_action_menu_follows_its_unit() {
    let mut s = session();
    activate(&mut s, pick(0));
    let before = menu_rect(s.state());
    let tile = s.state().units[0].tile;
    activate(&mut s, ADVANCE);
    assert_eq!(s.state().units[0].tile, [tile[0] + 1, tile[1]]);
    let after = menu_rect(s.state());
    // One tile is 720 / 8 = 90 virtual pixels at this zoom.
    assert_eq!(after[0] - before[0], 90, "{before:?} {after:?}");
    assert_eq!(after[1], before[1]);
    let tree = UiTree::of::<Tactics>(s.state());
    assert!(!tree.get(ADVANCE).unwrap().enabled && !tree.get(WAIT).unwrap().enabled);
}

#[test]
fn ending_the_turn_asks_first_and_the_enemies_answer() {
    let mut s = session();
    activate(&mut s, END_TURN);
    assert_eq!(s.state().confirm, Some(Ask::EndTurn));
    // The dialog is modal: the board's buttons are out of scope while it is open.
    assert_eq!(
        act(&mut s, UiAction::Activate(pick(1))),
        Some(Rejection::OutOfScope)
    );
    activate(&mut s, NO);
    assert_eq!((s.state().confirm, s.state().turn), (None, 1));
    activate(&mut s, END_TURN);
    act(&mut s, UiAction::Back);
    assert_eq!(s.state().confirm, None);
    let enemies = |s: &Session<Tactics>| -> Vec<[i32; 2]> {
        s.state().units[3..].iter().map(|u| u.tile).collect()
    };
    let before = enemies(&s);
    activate(&mut s, END_TURN);
    activate(&mut s, YES);
    assert_eq!(s.state().turn, 2);
    assert_ne!(enemies(&s), before);
}

#[test]
fn an_attack_is_confirmed_then_lands() {
    let mut s = session();
    // Bring the enemies in: end turns until one stands beside an ally that can reach it.
    let mut attacker = None;
    for _ in 0..8 {
        attacker = (0..3).find(|&n| s.state().target(n).is_some());
        if attacker.is_some() {
            break;
        }
        activate(&mut s, END_TURN);
        activate(&mut s, YES);
    }
    let me = attacker.expect("an enemy comes into reach");
    let foe = s.state().target(me).unwrap();
    let hp = s.state().units[foe].hp;
    activate(&mut s, pick(me));
    activate(&mut s, ATTACK);
    assert_eq!(s.state().confirm, Some(Ask::Attack(foe)));
    let question = UiTree::of::<Tactics>(s.state()).describe();
    assert!(
        question.contains(&format!("Attack {}?", s.state().units[foe].name)),
        "{question}"
    );
    activate(&mut s, YES);
    assert_eq!(s.state().units[foe].hp, hp.saturating_sub(4));
    assert!(s.state().units[me].done);
}

#[test]
fn the_same_actions_give_the_same_hash() {
    let script = [pick(1), ADVANCE, pick(2), WAIT, END_TURN, YES, pick(0)];
    let run = || {
        let mut s = session();
        for id in script {
            activate(&mut s, id);
        }
        s.hash()
    };
    assert_eq!(run(), run());
}
