//! Conformance test 30 of the UI toolkit contract (Fixed rules 10 and 11): player one's axis edges move the focus
//! by the fixed directional search on the settings, tactics and inventory fixtures, with `nav` overrides, `wrap`
//! containers, the modal trap and the repeat timing (after 18 ticks held, then every 6).

mod support;

use game::session::Session;
use game::widget::{Anchor, Place};
use game::{Game, Inputs, PlayerInput, UiAction, UiDir, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{Layout, Resolver, Strings, Theme, UiEnv, UiPointer, UiView, layout};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn laid(tree: &UiTree, camera: Option<&game::View>, catalog: Option<&Catalog>) -> Layout {
    let env = UiEnv::headless();
    let strings = Strings::new(catalog, &env.locale);
    let theme = Theme::default();
    layout(tree, &theme, &env, &strings, &UiView::new(), camera).0
}

struct Host {
    session: Session<Showcase>,
    resolver: Resolver,
    view: UiView,
    catalog: Catalog,
}

impl Host {
    fn at(screen: Screen, confirm: Option<Ask>) -> Host {
        let mut session = new_session();
        session.with_state(|s| {
            s.screen = screen;
            s.confirm = confirm;
        });
        Host {
            session,
            resolver: Resolver::new(),
            view: UiView::new(),
            catalog: catalog(),
        }
    }

    /// One tick holding `axis` on player one; returns the recorded UI action.
    fn tick(&mut self, axis: [i8; 2]) -> Option<UiAction> {
        let state = self.session.state();
        let tree = UiTree::of::<Showcase>(state);
        let camera = Showcase::view(state);
        let laid = laid(&tree, Some(&camera), Some(&self.catalog));
        let mut inputs = Inputs::default();
        inputs.players[0] = PlayerInput { axis, buttons: 0 };
        let env = UiEnv::headless();
        let pointer = UiPointer::default();
        self.resolver.resolve(
            &tree,
            &laid,
            &env,
            &mut self.view,
            pointer,
            &[],
            &[],
            &mut inputs,
        );
        self.session.step(&inputs);
        self.session.record().inputs.last().unwrap().ui
    }

    /// Presses `dir` once (one tick down, one tick up) and returns where the focus is.
    fn press(&mut self, dir: UiDir) -> Option<WidgetId> {
        self.tick(axis(dir));
        self.tick([0, 0]);
        self.session.state().ui.focus()
    }

    fn focus(&mut self, id: WidgetId) {
        self.session.step(&act(UiAction::Focus(id)));
    }
}

fn axis(dir: UiDir) -> [i8; 2] {
    match dir {
        UiDir::Up => [0, 1],
        UiDir::Down => [0, -1],
        UiDir::Left => [-1, 0],
        UiDir::Right => [1, 0],
    }
}

#[test]
fn settings_moves_by_distance_plus_twice_the_sideways_offset() {
    use UiDir::*;
    let mut host = Host::at(Screen::Settings, None);
    host.focus(TABS);
    // Down from the tabs: the volume slider straight below (142) beats the mute toggle down and left (63 + 2 * 167).
    assert_eq!(host.press(Down), Some(VOLUME));
    assert_eq!(host.press(Down), Some(SETTINGS_BACK));
    assert_eq!(host.press(Up), Some(VOLUME));
    assert_eq!(host.press(Up), Some(TABS));
    assert_eq!(host.press(Up), Some(TABS), "nothing above and no wrap");
    host.focus(SETTINGS_BACK);
    assert_eq!(host.press(Left), Some(VOLUME));
    assert_eq!(host.press(Left), Some(MUTE));
}

#[test]
fn the_tactics_menu_skips_its_disabled_button_and_wraps() {
    use UiDir::*;
    let mut host = Host::at(Screen::Tactics, None);
    host.focus(ATTACK);
    assert_eq!(host.press(Down), Some(ITEM), "Skill is disabled");
    assert_eq!(host.press(Down), Some(WAIT));
    assert_eq!(
        host.press(Down),
        Some(ATTACK),
        "the column wraps to its top"
    );
    assert_eq!(host.press(Up), Some(WAIT), "and to its bottom");
}

#[test]
fn the_inventory_grid_wraps_its_rows_and_leads_to_the_equipment() {
    use UiDir::*;
    let mut host = Host::at(Screen::Inventory, None);
    host.focus(bag_slot(0));
    assert_eq!(host.press(Right), Some(bag_slot(1)));
    assert_eq!(host.press(Down), Some(bag_slot(7)));
    host.focus(bag_slot(5));
    assert_eq!(host.press(Right), Some(bag_slot(0)), "the row wraps");
    assert_eq!(host.press(Left), Some(bag_slot(5)));
    host.focus(bag_slot(18));
    assert_eq!(host.press(Down), Some(HAND), "out of the grid, below it");
    assert_eq!(host.press(Down), Some(HAND), "nothing below the hand slot");
    host.focus(bag_slot(23));
    assert_eq!(host.press(Down), Some(BODY));
}

#[test]
fn a_modal_traps_the_focus() {
    use UiDir::*;
    let mut host = Host::at(Screen::Title, Some(Ask::Quit));
    assert_eq!(host.session.state().ui.focus(), None);
    // The first move repairs the focus to No (order 0), then the search starts from there.
    assert_eq!(host.press(Left), Some(YES));
    assert_eq!(host.press(Left), Some(YES));
    assert_eq!(
        host.press(Up),
        Some(YES),
        "the title's buttons are out of scope"
    );
    assert_eq!(host.press(Right), Some(NO));
}

#[test]
fn a_held_direction_repeats_after_18_ticks_then_every_6() {
    let mut host = Host::at(Screen::Inventory, None);
    host.focus(bag_slot(0));
    let mut moved = Vec::new();
    for tick in 0..40 {
        if let Some(UiAction::Focus(id)) = host.tick([0, -1]) {
            moved.push((tick, id));
        }
    }
    let expected = vec![
        (0, bag_slot(6)),
        (18, bag_slot(12)),
        (24, bag_slot(18)),
        (30, HAND),
    ];
    assert_eq!(moved, expected, "nothing past the hand slot at 36");
    assert_eq!(host.tick([0, 0]), None);
    assert_eq!(
        host.tick([0, 1]),
        Some(UiAction::Focus(bag_slot(19))),
        "up from the hand: the slot most nearly above"
    );
    assert_eq!(
        host.tick([0, -1]),
        Some(UiAction::Focus(HAND)),
        "a change of sign is a new edge"
    );
}

const A: WidgetId = WidgetId::of("nav.a", 0);
const B: WidgetId = WidgetId::of("nav.b", 0);
const C: WidgetId = WidgetId::of("nav.c", 0);

fn row_of_three(override_to: WidgetId, c_enabled: bool) -> UiTree {
    let mut tree = UiTree::default();
    tree.screen(WidgetId::of("nav", 0), Place::screen(Anchor::Center), |n| {
        n.row(|n| {
            n.button(A, "A").nav(UiDir::Right, override_to);
            n.button(B, "B");
            n.button(C, "C").enabled(c_enabled);
        })
        .gap(8);
    });
    tree.capture_navigation(true);
    tree
}

/// The recorded action after one tick holding `dir` on a fresh resolver.
fn step_once(tree: &UiTree, dir: UiDir) -> Option<UiAction> {
    let laid = laid(tree, None, None);
    let mut inputs = Inputs::default();
    inputs.players[0].axis = axis(dir);
    let env = UiEnv::headless();
    let pointer = UiPointer::default();
    Resolver::new().resolve(
        tree,
        &laid,
        &env,
        &mut UiView::new(),
        pointer,
        &[],
        &[],
        &mut inputs,
    );
    inputs.ui
}

#[test]
fn an_override_wins_when_its_target_can_take_the_focus() {
    assert_eq!(
        step_once(&row_of_three(C, true), UiDir::Right),
        Some(UiAction::Focus(C))
    );
    assert_eq!(
        step_once(&row_of_three(C, false), UiDir::Right),
        Some(UiAction::Focus(B)),
        "a disabled target falls back to the search"
    );
    assert_eq!(step_once(&row_of_three(C, true), UiDir::Left), None);
}

#[test]
fn without_captured_navigation_directions_do_nothing() {
    let mut tree = row_of_three(C, true);
    tree.capture_navigation(false);
    assert_eq!(step_once(&tree, UiDir::Right), None);
}
