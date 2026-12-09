//! Conformance test 32 of the UI toolkit contract (Fixed rule 12): the resolver records one action per tick from a
//! queue of at most 16. A `Focus` replaces a queued `Focus`, a `Set` replaces a queued `Set` on the same widget,
//! everything else keeps its order; a full queue drops the newest with `UiCue::DropRejected`; catch-up ticks
//! drain one each; blur clears the queue; and a queued action for a screen that has closed is rejected by the
//! session's check.

mod support;

use game::buttons::{ACTION, BACK, RUN};
use game::widget::{Anchor, Place, Rejection, t};
use game::{Game, Inputs, PlayerInput, UiAction, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{Layout, Resolver, Strings, Theme, UiControls, UiCue, UiEnv, UiPointer, UiView, layout};

const A: WidgetId = WidgetId::of("queue.a", 0);
const B: WidgetId = WidgetId::of("queue.b", 0);
const C: WidgetId = WidgetId::of("queue.c", 0);
const T: WidgetId = WidgetId::of("queue.tabs", 0);

fn env() -> UiEnv {
    UiEnv {
        controls: UiControls {
            next_tab: RUN,
            ..UiControls::default()
        },
        ..UiEnv::headless()
    }
}

/// Three buttons in a row under five tabs, capturing navigation.
fn menu() -> (UiTree, Layout) {
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("queue", 0),
        Place::screen(Anchor::Center),
        |n| {
            n.column(|n| {
                let labels: Vec<_> = (0..5).map(|_| t("tab")).collect();
                n.tabs(T, &labels, 0);
                n.row(|n| {
                    n.button(A, "A");
                    n.button(B, "B");
                    n.button(C, "C");
                })
                .gap(8);
            });
        },
    );
    tree.capture_navigation(true);
    let env = env();
    let strings = Strings::new(None, &env.locale);
    let (laid, _) = layout(
        &tree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        None,
    );
    (tree, laid)
}

struct Driver {
    tree: UiTree,
    laid: Layout,
    resolver: Resolver,
    view: UiView,
    cues: Vec<UiCue>,
}

impl Driver {
    fn new() -> Driver {
        let (tree, laid) = menu();
        Driver {
            tree,
            laid,
            resolver: Resolver::new(),
            view: UiView::new(),
            cues: Vec::new(),
        }
    }

    /// One due tick: an agent's action, player one's buttons and axis; the action it records.
    fn tick(&mut self, agent: Option<UiAction>, buttons: u16, axis: [i8; 2]) -> Option<UiAction> {
        let mut inputs = Inputs {
            ui: agent,
            ..Inputs::default()
        };
        inputs.players[0] = PlayerInput { axis, buttons };
        let cues = self.resolver.resolve(
            &self.tree,
            &self.laid,
            &env(),
            &mut self.view,
            UiPointer::default(),
            &[],
            &[],
            &mut inputs,
        );
        self.cues.extend(cues);
        inputs.ui
    }
}

#[test]
fn focus_and_set_merge_and_the_rest_keep_their_order() {
    use UiAction::*;
    let mut d = Driver::new();
    // The agent's focus on A is queued first; Right from it replaces it with B in place.
    let first = d.tick(Some(Focus(A)), ACTION | BACK | RUN, [1, 0]);
    assert_eq!(first, Some(Focus(B)));
    assert_eq!(
        d.resolver.queued(),
        3,
        "activate B, back, set the tabs to 1"
    );
    assert_eq!(d.tick(None, 0, [0, 0]), Some(Activate(B)));
    // A second tab step replaces the queued Set, counting from its value.
    assert_eq!(d.tick(None, RUN, [0, 0]), Some(Back));
    assert_eq!(d.resolver.queued(), 1);
    assert_eq!(d.tick(None, 0, [0, 0]), Some(Set(T, 2)));
    assert_eq!(d.tick(None, 0, [0, 0]), None);
}

#[test]
fn the_queue_holds_16_and_drops_the_newest() {
    let mut d = Driver::new();
    // Each pair of ticks queues four (two agent actions, confirm and back) and takes two.
    let mut waiting = Vec::new();
    for tick in 0..16 {
        let buttons = if tick % 2 == 0 { ACTION | BACK } else { 0 };
        d.tick(Some(UiAction::Activate(C)), buttons, [0, 0]);
        waiting.push(d.resolver.queued());
    }
    assert_eq!(
        waiting,
        [2, 2, 4, 4, 6, 6, 8, 8, 10, 10, 12, 12, 14, 14, 15, 15]
    );
    // At tick 14 the agent's action and confirm's filled the queue to 16, and back was dropped.
    assert_eq!(d.cues, vec![UiCue::DropRejected(WidgetId::default())]);
    d.tick(Some(UiAction::Activate(B)), ACTION | BACK, [0, 0]);
    assert_eq!(d.resolver.queued(), 15);
    assert_eq!(
        d.cues[1..],
        [
            UiCue::DropRejected(B),
            UiCue::DropRejected(WidgetId::default())
        ],
        "the agent's B fills the last place; confirm's, on B, and back's are dropped"
    );
    let rest: Vec<_> = (0..16).map(|_| d.tick(None, 0, [0, 0])).collect();
    assert_eq!(
        rest[14],
        Some(UiAction::Activate(B)),
        "the newest kept is last"
    );
    assert_eq!(rest[15], None);
}

#[test]
fn catch_up_ticks_drain_one_each_in_order() {
    use UiAction::*;
    let mut d = Driver::new();
    d.tick(Some(Activate(C)), ACTION | BACK, [0, 0]);
    d.tick(Some(Activate(B)), 0, [0, 0]);
    let drained: Vec<_> = (0..4).map(|_| d.tick(None, 0, [0, 0])).collect();
    assert_eq!(drained, vec![Some(Back), Some(Activate(B)), None, None]);
}

#[test]
fn blur_clears_the_queue() {
    let mut d = Driver::new();
    d.tick(Some(UiAction::Activate(C)), ACTION | BACK, [0, 0]);
    assert_eq!(d.resolver.queued(), 2);
    d.resolver.blur(&mut d.view);
    assert_eq!(d.resolver.queued(), 0);
    assert_eq!(d.tick(None, 0, [0, 0]), None);
}

#[test]
fn a_queued_action_for_a_closed_screen_is_rejected() {
    let catalog = {
        let en = Locale::parse("en").unwrap();
        let mut c = Catalog::new(en.clone());
        c.load(en, "en.json", STRINGS_EN).unwrap();
        c
    };
    let mut session = new_session();
    let mut resolver = Resolver::new();
    let mut view = UiView::new();
    let mut recorded = Vec::new();
    for (agent, axis) in [(Some(UiAction::Activate(PLAY)), [0, -1]), (None, [0, 0])] {
        let state = session.state();
        let tree = UiTree::of::<Showcase>(state);
        let env = UiEnv::headless();
        let strings = Strings::new(Some(&catalog), &env.locale);
        let camera = Showcase::view(state);
        let (laid, _) = layout(
            &tree,
            &Theme::default(),
            &env,
            &strings,
            &view,
            Some(&camera),
        );
        let mut inputs = Inputs {
            ui: agent,
            ..Inputs::default()
        };
        inputs.players[0].axis = axis;
        resolver.resolve(
            &tree,
            &laid,
            &env,
            &mut view,
            UiPointer::default(),
            &[],
            &[],
            &mut inputs,
        );
        assert!(
            inputs.ui.is_some(),
            "the resolver offers an action each tick"
        );
        session.step(&inputs);
        recorded.push(session.record().inputs.last().unwrap().ui);
    }
    assert_eq!(recorded, vec![Some(UiAction::Activate(PLAY)), None]);
    assert_eq!(
        session.ui_rejection(),
        Some(Rejection::Unknown),
        "settings closed with the title"
    );
    assert_eq!(session.state().screen, Screen::Tactics);
}
