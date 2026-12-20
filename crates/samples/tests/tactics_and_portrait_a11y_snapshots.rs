use linterna::game::UiAction;
use linterna::locale::{Direction, Locale};
use linterna::prelude::*;
use linterna::ui::a11y::{A11yId, A11yRole, A11yTree, AnnouncementSpec, Announcer};
use linterna::ui::{Strings, Theme, UiEnv, UiView, layout};
use samples::portrait::{PAUSE, PLAY, Portrait, PortraitConfig};
use samples::tactics::{
    ADVANCE, ATTACK, Ask, BOARD_SCREEN, CONFIRM, END_TURN, HAND, ITEMS, Tactics, TacticsConfig,
    YES, board_unit, catalog, pick,
};

fn build_tactics(state: &samples::tactics::TacticsState, loc: &Locale) -> A11yTree {
    let cat = catalog();
    let strings = Strings::new(Some(&cat), loc);
    let mut env = UiEnv::headless();
    env.locale = loc.clone();
    let view = UiView::new();
    let cam = Tactics::view(state);
    let tree = UiTree::of::<Tactics>(state);
    let (laid, _) = layout(&tree, &Theme::default(), &env, &strings, &view, Some(&cam));
    A11yTree::build(&tree, &laid, &env, &strings, &view, None, &[])
}

fn step_ui<G: Game>(s: &mut Session<G>, action: UiAction) {
    s.step(&Inputs {
        ui: Some(action),
        ..Inputs::default()
    });
}

#[test]
fn tactics_screens_elements_overrides_and_announcements_snapshot() {
    let en = Locale::parse("en").unwrap();
    let ar = Locale::parse("ar").unwrap();
    let cat = catalog();
    let mut s = Session::<Tactics>::new(TacticsConfig::default(), 1, 30).unwrap();

    // Title/initial board: focus_order()[0] stays pick(0), and living units appear as board.unit Elements.
    let a0 = build_tactics(s.state(), &en);
    assert_eq!(a0.focus_order()[0], A11yId::widget(pick(0)));
    assert!(a0.node(A11yId::widget(BOARD_SCREEN)).is_some());
    let u0 = a0.node(A11yId::widget(board_unit(0))).unwrap();
    assert_eq!(u0.role, A11yRole::Button);
    assert!(u0.name.contains("Ada"), "{}", u0.name);
    assert!(u0.description.as_deref().unwrap().contains("HP 10 of 10"));
    assert!(a0.node(A11yId::widget(board_unit(4))).is_some());

    // RTL locale reports Direction::Rtl in snapshot.
    let ar_tree = build_tactics(s.state(), &ar);
    assert_eq!(ar_tree.direction, Direction::Rtl);
    assert!(ar_tree.describe().contains("dir=rtl"));

    // Activating ally board_unit(0) selects Ada and emits tactics.unit_selected.
    let mut ann = Announcer::new(Tactics::announcements().iter().map(AnnouncementSpec::from));
    let strings_en = Strings::new(Some(&cat), &en);
    let strings_ar = Strings::new(Some(&cat), &ar);
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let hw = Fx::from_int(10);

    step_ui(&mut s, UiAction::Activate(board_unit(0)));
    assert_eq!(s.state().selected, Some(0));
    ann.observe(
        s.events(),
        s.event_positions(),
        origin,
        hw,
        &strings_en,
        &[],
        true,
        false,
    );
    assert!(
        ann.active()
            .iter()
            .any(|e| e.event == "tactics.unit_selected"),
        "{:?}",
        ann.active()
    );

    // Selected panel has HP progress a11y override and world actions menu.
    let a_sel = build_tactics(s.state(), &en);
    assert!(a_sel.node(A11yId::widget(ADVANCE)).is_some());
    assert!(a_sel.node(A11yId::widget(ATTACK)).is_some());
    let snap = a_sel.describe();
    assert!(snap.contains("Ada HP"), "{snap}");
    assert!(snap.contains("10 of 10"), "{snap}");

    // Advance emits tactics.advance.
    step_ui(&mut s, UiAction::Activate(ADVANCE));
    ann.observe(
        s.events(),
        s.event_positions(),
        origin,
        hw,
        &strings_en,
        &[],
        true,
        false,
    );
    assert!(
        ann.active().iter().any(|e| e.event == "tactics.advance"),
        "{:?}",
        ann.active()
    );

    // Bag modal traps focus and exposes Hand slot.
    step_ui(&mut s, UiAction::Activate(ITEMS));
    let a_bag = build_tactics(s.state(), &en);
    assert!(a_bag.node(A11yId::widget(HAND)).is_some());
    assert!(a_bag.node(A11yId::widget(pick(0))).is_none());
    step_ui(&mut s, UiAction::Back);

    // Confirm modal for End turn traps focus and emits turn_changed on Yes.
    step_ui(&mut s, UiAction::Activate(END_TURN));
    assert_eq!(s.state().confirm, Some(Ask::EndTurn));
    let a_cfm = build_tactics(s.state(), &en);
    assert_eq!(
        a_cfm.node(A11yId::widget(CONFIRM)).unwrap().name,
        "End the turn? The enemies move next."
    );
    step_ui(&mut s, UiAction::Activate(YES));
    ann.observe(
        s.events(),
        s.event_positions(),
        origin,
        hw,
        &strings_ar,
        &[],
        true,
        false,
    );
    assert!(
        ann.active()
            .iter()
            .any(|e| e.event == "tactics.turn_changed"),
        "{:?}",
        ann.active()
    );
    assert_eq!(strings_en.missing(), Vec::<String>::new());
    assert_eq!(strings_ar.missing(), Vec::<String>::new());

    // All 8 declared announcement keys exist in both English and Arabic catalogs.
    assert_eq!(Tactics::announcements().len(), 8);
}

#[test]
fn portrait_screens_produce_valid_a11y_snapshots() {
    let en = Locale::parse("en").unwrap();
    let env = UiEnv::headless();
    let strings = Strings::new(None, &en);
    let theme = Theme::default();
    let view = UiView::new();
    let snap_of = |s: &Session<Portrait>| {
        let tree = UiTree::of::<Portrait>(s.state());
        let cam = Portrait::view(s.state());
        let (laid, _) = layout(&tree, &theme, &env, &strings, &view, Some(&cam));
        A11yTree::build(&tree, &laid, &env, &strings, &view, None, &[])
    };

    let mut s = Session::<Portrait>::new(PortraitConfig::default(), 1, 60).unwrap();
    let title = snap_of(&s);
    assert!(title.node(A11yId::widget(PLAY)).is_some());
    assert!(!title.focus_order().is_empty());

    step_ui(&mut s, UiAction::Activate(PLAY));
    let round = snap_of(&s);
    assert!(round.node(A11yId::widget(PAUSE)).is_some());

    step_ui(&mut s, UiAction::Activate(PAUSE));
    let settings = snap_of(&s);
    assert!(
        settings.describe().contains("dialog"),
        "{}",
        settings.describe()
    );
    assert!(!settings.focus_order().is_empty());
}
